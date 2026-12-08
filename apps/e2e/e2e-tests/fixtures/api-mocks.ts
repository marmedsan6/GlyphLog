/**
 * Mocks de endpoints REST de la API (no LLM) para tests E2E.
 *
 * Complementa a `llm-mocks.ts` (que mockea los endpoints de Claude/Bedrock):
 * aquí se interceptan las llamadas "normales" que conviene controlar en un
 * test concreto: crear entradas (POST /entries/), conversaciones persistentes
 * del chat (GET y DELETE sobre /ai/conversations), análisis de canales de YouTube en
 * la página /discover/youtube y subida/borrado de avatar de perfil.
 *
 * Los patrones usan un glob del estilo `**\/api\/v1\/...` porque el frontend
 * llama directo a la URL absoluta de la API (VITE_API_URL), no al proxy Vite.
 */
import type { Page } from '@playwright/test';
import { mockRecommendations, mockYoutubeDiscovery } from './llm-mocks';

/** Entrada creada mockeada (eco del body que envía el frontend). */
export interface MockCreatedEntry {
  id: string;
  title: string;
  type: string;
  status: string;
  [key: string]: unknown;
}

/**
 * Mockea POST /api/v1/entries/ (añadir a la colección desde chat/recomendaciones/
 * YouTube). Devuelve 201 con la entrada "creada".
 *
 * Las peticiones que no sean POST a exactamente `/entries/` pasan al servidor
 * real (`route.fallback()`), así que un GET a la colección dentro del mismo
 * test seguirá funcionando contra la API real.
 *
 * @param onCreated callback opcional invocado con el body parseado (JSON o form)
 */
export async function mockCreateEntry(
  page: Page,
  onCreated?: (entry: MockCreatedEntry) => void
): Promise<void> {
  // Ojo: el frontend usa DOS rutas distintas para crear entradas:
  //  - addSuggestionToCollection (chat YT / discover) → POST '/entries/' con JSON
  //  - useCreateEntry → entry.service → POST '/entries' con FormData (sin slash)
  // El glob cubre ambas; dentro se filtra por método y path exacto.
  await page.route('**/api/v1/entries**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    const isCreatePath = path === '/api/v1/entries' || path === '/api/v1/entries/';
    if (request.method() !== 'POST' || !isCreatePath) {
      await route.fallback();
      return;
    }
    const postData = request.postData();
    let body: Record<string, unknown> = {};
    try {
      body = postData ? (JSON.parse(postData) as Record<string, unknown>) : {};
    } catch {
      // FormData multipart: extraer el campo title del body crudo
      const match = postData?.match(/name="title"\r?\n\r?\n([^\r\n]+)/);
      const typeMatch = postData?.match(/name="type"\r?\n\r?\n([^\r\n]+)/);
      const statusMatch = postData?.match(/name="status"\r?\n\r?\n([^\r\n]+)/);
      body = {
        title: match?.[1],
        type: typeMatch?.[1],
        status: statusMatch?.[1],
      };
    }
    const entry: MockCreatedEntry = {
      id: 'e2e-mock-entry-1',
      title: String(body.title ?? 'Entrada e2e'),
      type: String(body.type ?? 'anime'),
      status: String(body.status ?? 'plan_to_watch'),
      ...body,
    };
    onCreated?.(entry);
    await route.fulfill({
      status: 201,
      contentType: 'application/json',
      body: JSON.stringify({
        id: entry.id,
        user_id: 'e2e-user',
        title: entry.title,
        type: entry.type,
        status: entry.status,
        rating: null,
        year: null,
        notes: null,
        cover_image: null,
        genres: null,
        progress_unit: 'episodes',
        progress_total: null,
        current_progress: 0,
        has_history: false,
        created_at: '2026-08-18T12:00:00Z',
        updated_at: '2026-08-18T12:00:00Z',
      }),
    });
  });
}

/** Mensaje persistido de una conversación mockeada. */
export interface MockConversationMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  metadata?: Record<string, unknown>;
  created_at: string;
}

/** Conversación mockeada (lista + detalle). */
export interface MockConversation {
  id: string;
  title: string;
  created_at: string;
  updated_at: string;
  messages?: MockConversationMessage[];
}

/**
 * Mockea el CRUD de conversaciones persistentes del chat:
 *   GET    /api/v1/ai/conversations        → lista paginada
 *   GET    /api/v1/ai/conversations/{id}   → detalle con mensajes
 *   DELETE /api/v1/ai/conversations/{id}   → 204 y la quita de la lista
 *
 * El array `conversations` es mutable y se devuelve por referencia: el test
 * puede push/splice para simular que el backend crea o borra conversaciones
 * (p. ej. tras enviar el primer mensaje del chat).
 */
export async function mockConversationsApi(
  page: Page,
  conversations: MockConversation[]
): Promise<void> {
  await page.route('**/api/v1/ai/conversations**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    const method = request.method();
    const detailMatch = path.match(/\/api\/v1\/ai\/conversations\/([^/]+)$/);

    if (method === 'GET' && !detailMatch) {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          conversations,
          total: conversations.length,
          page: 1,
          limit: 15,
          total_pages: 1,
        }),
      });
      return;
    }

    if (method === 'GET' && detailMatch) {
      const conv = conversations.find((c) => c.id === detailMatch[1]);
      if (!conv) {
        await route.fulfill({
          status: 404,
          contentType: 'application/json',
          body: JSON.stringify({ detail: 'Conversation not found' }),
        });
        return;
      }
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          id: conv.id,
          title: conv.title,
          created_at: conv.created_at,
          updated_at: conv.updated_at,
          messages: conv.messages ?? [],
        }),
      });
      return;
    }

    if (method === 'DELETE' && detailMatch) {
      const idx = conversations.findIndex((c) => c.id === detailMatch[1]);
      if (idx >= 0) conversations.splice(idx, 1);
      await route.fulfill({ status: 204, body: '' });
      return;
    }

    await route.fallback();
  });
}

/**
 * Mockea POST /api/v1/ai/recommendations (recomendaciones desde el chat GlyphAI).
 * Devuelve las recomendaciones de `mockRecommendations`.
 */
export async function mockChatRecommendations(page: Page): Promise<void> {
  await page.route('**/api/v1/ai/recommendations', async (route) => {
    if (route.request().method() !== 'POST') {
      await route.fallback();
      return;
    }
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        conversation_id: 'mock-conv-rec',
        recommendations: mockRecommendations.recommendations,
        metadata: mockRecommendations.metadata,
      }),
    });
  });
}

/**
 * Mockea POST /api/v1/discover/youtube/analyze (página /discover/youtube).
 * Devuelve las sugerencias de `mockYoutubeDiscovery` (sin conversation_id).
 */
export async function mockAnalyzeChannels(page: Page): Promise<void> {
  await page.route('**/api/v1/discover/youtube/analyze', async (route) => {
    if (route.request().method() !== 'POST') {
      await route.fallback();
      return;
    }
    const { conversation_id: _omit, ...payload } = mockYoutubeDiscovery;
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(payload),
    });
  });
}

/**
 * Mockea POST /api/v1/users/me/avatar (subida de avatar de perfil, multipart).
 */
export async function mockAvatarUpload(page: Page): Promise<void> {
  await page.route('**/api/v1/users/me/avatar', async (route) => {
    if (route.request().method() !== 'POST') {
      await route.fallback();
      return;
    }
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ avatar_url: 'http://localhost:8000/uploads/avatars/e2e-avatar.png' }),
    });
  });
}

/**
 * Mockea DELETE /api/v1/users/me/avatar (eliminar avatar de perfil).
 */
export async function mockAvatarDelete(page: Page): Promise<void> {
  await page.route('**/api/v1/users/me/avatar', async (route) => {
    if (route.request().method() !== 'DELETE') {
      await route.fallback();
      return;
    }
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        id: 'e2e-user',
        email: 'e2e@example.com',
        username: 'e2e_user',
        bio: null,
        avatar_url: null,
      }),
    });
  });
}
