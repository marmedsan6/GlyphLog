/**
 * Servicio de IA de GlyphAI (chat con streaming SSE).
 *
 * - `streamChat`: POST /ai/chat con fetch nativo + ReadableStream.
 *   No se usa axios ni EventSource porque necesitamos enviar body (POST)
 *   y leer el stream incrementalmente. EventSource solo soporta GET.
 * - `getConversations` / `getConversation` / `deleteConversation`:
 *   CRUD de conversaciones persistentes (issue #45/#47) vía apiClient.
 */

import { apiClient } from '@/lib/api-client'
import { env } from '@/lib/env'
import { getAccessToken } from '@/lib/auth-token'
import { clearSession } from '@/lib/session'
import type { components } from '@/types/api'
import type { EntryStatus, EntryType } from '@/types'
import type { Recommendation } from '@/services/recommendation.service'
import type { YoutubeSuggestion } from '@/types/youtube-discovery'

export type ChatRole = components['schemas']['ChatRole']
export type ChatMessageInput = components['schemas']['ChatMessage']

export type ConversationListItem = components['schemas']['ConversationListItem']
export type ConversationResponse = components['schemas']['ConversationResponse']
export type ChatMessageResponse = components['schemas']['ChatMessageResponse']
export type PaginatedConversationsResponse =
  components['schemas']['PaginatedConversationsResponse']

/** Cambio en la colección que GlyphAI propone y el usuario guarda o descarta. */
export type ChatProposal = Omit<components['schemas']['ChatProposal'], 'args'>

export type ProposalDecision = 'save' | 'discard'

/** Lo que se pidió, no los resultados: las tarjetas se piden aparte y no gastan IA. */
export interface ListingQuery {
  /** El catálogo, o lo que ya está en la colección. */
  source: 'catalog' | 'collection'
  type: EntryType
  year: number | null
  season: components['schemas']['AnimeSeason'] | null
  month: number | null
  genre: string | null
  /** Solo en la colección. Los mensajes guardados antes del hito 1.1.2 no lo traen. */
  status?: EntryStatus | null
}
export type ListingItem = components['schemas']['ListingItem']
export type ListingPage = components['schemas']['ListingPage']

/** Payload estructurado persistido en un mensaje del asistente. */
export interface ChatMessageMetadata {
  recommendations?: Recommendation[]
  suggestions?: YoutubeSuggestion[]
  proposals?: ChatProposal[]
  listings?: ListingQuery[]
  /** Obras que encajan con una descripción, ya comprobadas en la colección o el catálogo. */
  candidates?: ListingItem[]
  loading?: 'youtube' | 'recommendations' | boolean
}

/** Respuesta de POST /ai/recommendations. */
export type GenerateChatRecommendationsResponse =
  components['schemas']['GenerateChatRecommendationsResponse']

/** Eventos parseados del stream SSE de /ai/chat. */
export type AIStreamEvent =
  | { type: 'conversation_id'; conversationId: string }
  | { type: 'delta'; delta: string }
  | { type: 'tool'; result: string }
  | { type: 'proposals'; proposals: ChatProposal[] }
  | { type: 'listings'; listings: ListingQuery[] }
  | { type: 'candidates'; candidates: ListingItem[] }
  | { type: 'done' }
  | { type: 'error'; message: string; code?: string }

const CHAT_ENDPOINT = `${env.apiUrl}/ai/chat`

/**
 * Envía los mensajes a GlyphAI y consume la respuesta en streaming (SSE).
 *
 * El backend emite:
 *   1. `data: {"conversation_id": "..."}` — id de la conversación creada/reanudada
 *   2. `data: {"delta": "texto"}` × N, intercalado con `data: {"tool": "resultado"}`
 *      cada vez que GlyphAI usa una herramienta sobre la colección
 *   3. `data: {"proposals": [...]}` — solo si propone cambios; ya están persistidos
 *   4. `data: {"listings": [...]}` — solo si enseña listados
 *   5. `data: {"candidates": [...]}` — solo si busca una obra por su descripción
 *   6. `data: [DONE]` — o `data: {"error": "..."}` si falla a mitad del stream
 *
 * Errores HTTP: 401 → sesión expirada (limpiar y redirigir, como el interceptor
 * de axios); 503 → servicio no configurado; 422/502 → detail del backend.
 */
export async function* streamChat(
  messages: ChatMessageInput[],
  conversationId?: string | null
): AsyncGenerator<AIStreamEvent> {
  const token = getAccessToken()
  const response = await fetch(CHAT_ENDPOINT, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: JSON.stringify({
      messages,
      conversation_id: conversationId ?? null,
    }),
  })

  if (response.status === 401) {
    // Misma política que el interceptor de axios: limpiar sesión y avisar.
    clearSession()
    window.location.href = '/login?sessionExpired=1'
    throw new Error('Sesión expirada. Vuelve a iniciar sesión.')
  }

  if (!response.ok) {
    throw await extractApiError(response)
  }

  const reader = response.body?.getReader()
  if (!reader) {
    throw new Error('Tu navegador no soporta streaming de respuestas.')
  }

  const decoder = new TextDecoder()
  let buffer = ''

  while (true) {
    const { done, value } = await reader.read()
    if (done) break
    buffer += decoder.decode(value, { stream: true })

    // Los eventos SSE llegan separados por \n\n; se procesan línea a línea.
    const lines = buffer.split('\n')
    buffer = lines.pop() ?? ''
    for (const line of lines) {
      const trimmed = line.trim()
      if (!trimmed.startsWith('data: ')) continue
      const payload = trimmed.slice('data: '.length)
      if (payload === '[DONE]') {
        yield { type: 'done' }
        return
      }
      try {
        const data: Record<string, unknown> = JSON.parse(payload)
        if (typeof data.conversation_id === 'string') {
          yield { type: 'conversation_id', conversationId: data.conversation_id }
        } else if (typeof data.delta === 'string') {
          yield { type: 'delta', delta: data.delta }
        } else if (typeof data.tool === 'string') {
          yield { type: 'tool', result: data.tool }
        } else if (Array.isArray(data.proposals)) {
          yield { type: 'proposals', proposals: data.proposals as ChatProposal[] }
        } else if (Array.isArray(data.listings)) {
          yield { type: 'listings', listings: data.listings as ListingQuery[] }
        } else if (Array.isArray(data.candidates)) {
          yield { type: 'candidates', candidates: data.candidates as ListingItem[] }
        } else if (typeof data.error === 'string') {
          yield { type: 'error', message: data.error, code: typeof data.code === 'string' ? data.code : undefined }
        }
      } catch {
        // Chunk malformado: se ignora y se sigue con el siguiente.
      }
    }
  }
}

/** Extrae el `detail` del body de error del backend con fallback genérico. */
async function extractApiError(response: Response): Promise<Error> {
  try {
    const body: unknown = await response.json()
    if (typeof body === 'object' && body !== null && 'detail' in body) {
      const detail = (body as { detail: unknown }).detail
      if (typeof detail === 'string') {
        return Object.assign(new Error(detail), { code: 'code' in body ? body.code : undefined })
      }
    }
  } catch {
    // body no JSON — se usa el fallback
  }
  return new Error(`Error del servidor (${response.status})`)
}

/**
 * Genera recomendaciones desde el chat de GlyphAI y las persiste en la
 * conversación (POST /ai/recommendations). Devuelve el id de la conversación
 * (creada o reanudada) junto con la lista y metadata.
 */
export async function generateChatRecommendations(
  type: EntryType,
  conversationId?: string | null
): Promise<GenerateChatRecommendationsResponse> {
  const response = await apiClient.post<GenerateChatRecommendationsResponse>(
    '/ai/recommendations',
    {
      type,
      conversation_id: conversationId ?? null,
    }
  )
  return response.data
}

// ── Conversaciones persistentes (issue #45/#47) ─────────────────────────────

export async function getConversations(
  page = 1,
  limit = 15
): Promise<PaginatedConversationsResponse> {
  const response = await apiClient.get<PaginatedConversationsResponse>(
    '/ai/conversations',
    { params: { page, limit } }
  )
  return response.data
}

export async function getConversation(id: string): Promise<ConversationResponse> {
  const response = await apiClient.get<ConversationResponse>(`/ai/conversations/${id}`)
  return response.data
}

export async function deleteConversation(id: string): Promise<void> {
  await apiClient.delete(`/ai/conversations/${id}`)
}

/** Guarda o descarta un cambio propuesto por GlyphAI y devuelve su nuevo estado. */
export async function decideProposal(
  conversationId: string,
  proposalId: string,
  decision: ProposalDecision
): Promise<ChatProposal> {
  const response = await apiClient.post<ChatProposal>(
    `/ai/conversations/${conversationId}/proposals/${proposalId}/${decision}`
  )
  return response.data
}

/** Una página de un listado. Los campos vacíos no se mandan: la API los rechaza. */
export async function getListing(query: ListingQuery, page: number): Promise<ListingPage> {
  const { source, type, year, season, month, genre, status } = query
  const response = await apiClient.get<ListingPage>('/ai/listings', {
    params: {
      source,
      type,
      ...(year ? { year } : {}),
      ...(status ? { status } : {}),
      ...(season ? { season } : {}),
      ...(month ? { month } : {}),
      ...(genre ? { genre } : {}),
      page,
    },
  })
  return response.data
}
