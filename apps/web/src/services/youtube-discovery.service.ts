/**
 * Servicio para el sistema de descubrimiento desde YouTube.
 */

import { apiClient } from '@/lib/api-client'
import { createEntry } from '@/services/entry.service'
import type { EntryCreate, EntryType } from '@/types'
import type { components } from '@/types/api'

/**
 * Respuesta del descubrimiento de YouTube desde el chat.
 */
export type GenerateChatYoutubeResponse = components['schemas']['GenerateChatYoutubeResponse']

/**
 * Lanza el descubrimiento de YouTube desde el chat y persiste las sugerencias
 * en la conversación (POST /ai/youtube).
 *
 * @param channelUrls - URLs de canales pegadas (máximo 5)
 * @param conversationId - Conversación a la que asociar (opcional)
 */
export async function generateChatYoutubeDiscovery(
  channelUrls: string[],
  conversationId?: string | null
): Promise<GenerateChatYoutubeResponse> {
  const response = await apiClient.post<GenerateChatYoutubeResponse>(
    '/ai/youtube',
    {
      channel_urls: channelUrls,
      conversation_id: conversationId ?? null,
    }
  )
  return response.data
}

/**
 * Añade una sugerencia a la colección del usuario.
 *
 * Usa `createEntry` (POST /entries con multipart/form-data), el mismo endpoint
 * y formato que el alta de entradas desde el formulario: el backend acepta
 * form-data, no JSON (un POST JSON a /entries devuelve 422).
 *
 * @param title - Título del contenido recomendado
 * @param type - Tipo de contenido
 * @returns Entrada creada
 */
export async function addSuggestionToCollection(
  title: string,
  type: EntryType
) {
  const body: EntryCreate = {
    title,
    type,
    status: 'plan_to_watch',
    rating: null,
    year: null,
    notes: null,
    cover_image: null,
    progress_total: null,
  }

  return createEntry(body)
}
