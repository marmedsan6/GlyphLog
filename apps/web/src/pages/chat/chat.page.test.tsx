import { describe, expect, it, vi, beforeEach } from 'vitest'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { ChatPage } from './chat.page'
import {
  deleteConversation,
  getConversation,
  getConversations,
  streamChat,
} from '@/services/ai.service'
import { getProfile } from '@/services/profile.service'
import { generateChatYoutubeDiscovery } from '@/services/youtube-discovery.service'
import { useYoutubeChannelsStore } from '@/stores/youtube-channels.store'
import { makeProfile } from '@/test/fixtures/profile'
import { TestQueryProvider } from '@/test/query-client-provider'

vi.mock('@/services/ai.service')
vi.mock('@/services/profile.service')
vi.mock('@/services/youtube-discovery.service')

const mockStreamChat = vi.mocked(streamChat)
const mockGetConversations = vi.mocked(getConversations)
const mockGetConversation = vi.mocked(getConversation)
const mockDeleteConversation = vi.mocked(deleteConversation)

function makeConversations() {
  return {
    conversations: [
      {
        id: 'conv-1',
        title: 'Recomendaciones de anime',
        created_at: '2026-08-01T10:00:00Z',
        updated_at: '2026-08-06T10:00:00Z',
      },
    ],
    total: 1,
    page: 1,
    limit: 15,
    total_pages: 1,
  }
}

function makeDetail(truncated = false) {
  return {
    truncated,
    id: 'conv-1',
    title: 'Recomendaciones de anime',
    created_at: '2026-08-01T10:00:00Z',
    updated_at: '2026-08-06T10:00:00Z',
    messages: [
      {
        id: 'msg-1',
        role: 'user',
        content: '¿Qué anime me recomiendas?',
        created_at: '2026-08-06T10:00:00Z',
      },
      {
        id: 'msg-2',
        role: 'assistant',
        content: 'Te recomiendo Frieren',
        created_at: '2026-08-06T10:00:01Z',
      },
    ],
  }
}

function renderPage() {
  return render(
    <TestQueryProvider>
      <ChatPage />
    </TestQueryProvider>
  )
}

describe('ChatPage', () => {
  beforeEach(() => {
    mockStreamChat.mockReset()
    mockGetConversations.mockReset()
    mockGetConversation.mockReset()
    mockDeleteConversation.mockReset()
    mockGetConversations.mockResolvedValue(makeConversations() as never)
    vi.mocked(getProfile).mockResolvedValue(makeProfile())
    useYoutubeChannelsStore.setState({ channels: [] })
  })

  it('la bienvenida no propone los tipos apagados', async () => {
    vi.mocked(getProfile).mockResolvedValue(makeProfile({ hidden_types: ['anime'] }))
    renderPage()

    await waitFor(() =>
      expect(screen.queryByText('¿Qué animes salen esta temporada?')).not.toBeInTheDocument()
    )
    expect(screen.getByText('¿Qué juego encaja con mis gustos?')).toBeInTheDocument()
  })

  it('guarda los canales de YouTube, analiza los que ya había y no admite otra dirección', async () => {
    const saved = 'https://www.youtube.com/@Gigguk'
    useYoutubeChannelsStore.setState({ channels: [saved] })
    vi.mocked(generateChatYoutubeDiscovery).mockResolvedValue({
      conversation_id: 'conv-2',
      suggestions: [],
    } as never)
    renderPage()
    fireEvent.click(await screen.findByText('Mira qué recomiendan mis canales de YouTube'))

    const panel = within(screen.getByRole('region', { name: 'Descubrimiento YouTube' }))
    expect(panel.getByText('youtube.com/@Gigguk')).toBeInTheDocument()
    expect(panel.getByText('1 de 5 canales. Se quedan guardados.')).toBeInTheDocument()

    const field = panel.getByLabelText('Dirección del canal')
    for (const wrong of ['', 'https://example.com/@canal', 'https://www.youtube.com/watch?v=1']) {
      fireEvent.change(field, { target: { value: wrong } })
      fireEvent.click(panel.getByRole('button', { name: 'Añadir' }))
      expect(useYoutubeChannelsStore.getState().channels).toEqual([saved])
    }
    const added = 'https://www.youtube.com/@TheAnimeMan'
    fireEvent.change(field, { target: { value: added } })
    fireEvent.click(panel.getByRole('button', { name: 'Añadir' }))
    expect(window.localStorage.getItem('glyphlog_youtube_channels')).toBe(
      JSON.stringify([saved, added])
    )

    fireEvent.click(panel.getByRole('button', { name: 'Analizar' }))
    expect(generateChatYoutubeDiscovery).toHaveBeenCalledWith([saved, added], null)
    expect(screen.queryByRole('region', { name: 'Descubrimiento YouTube' })).toBeNull()
  })

  it('con cinco canales no deja añadir más y se puede quitar uno', async () => {
    useYoutubeChannelsStore.setState({
      channels: [1, 2, 3, 4, 5].map((n) => `https://www.youtube.com/@canal${n}`),
    })
    renderPage()
    fireEvent.click(await screen.findByText('Mira qué recomiendan mis canales de YouTube'))
    const panel = within(screen.getByRole('region', { name: 'Descubrimiento YouTube' }))
    expect(panel.queryByLabelText('Dirección del canal')).not.toBeInTheDocument()
    fireEvent.click(panel.getByRole('button', { name: 'Quitar youtube.com/@canal3' }))
    expect(panel.getByLabelText('Dirección del canal')).toBeInTheDocument()
    expect(panel.getByText('4 de 5 canales. Se quedan guardados.')).toBeInTheDocument()
  })

  it('muestra la pantalla de bienvenida con sugerencias sin conversación activa', async () => {
    renderPage()

    await waitFor(() => expect(screen.getByText('Habla con GlyphAI')).toBeDefined())
    expect(screen.getByText('¿Qué animes salen esta temporada?')).toBeDefined()
  })

  it('una sugerencia inicia el chat y muestra la respuesta en streaming', async () => {
    mockStreamChat.mockImplementation(async function* () {
      yield { type: 'delta', delta: 'Te recomiendo Frieren' }
      yield { type: 'done' }
    })

    renderPage()

    fireEvent.click(await screen.findByText('¿Qué animes salen esta temporada?'))

    await waitFor(() => {
      expect(screen.getByText('Te recomiendo Frieren')).toBeDefined()
    })
    expect(mockStreamChat).toHaveBeenCalledTimes(1)
  })

  it('la sidebar lista conversaciones y al seleccionar carga su historial', async () => {
    mockGetConversation.mockResolvedValue(makeDetail() as never)

    renderPage()

    fireEvent.click(await screen.findByText('Recomendaciones de anime'))

    await waitFor(() => {
      expect(screen.getByText('¿Qué anime me recomiendas?')).toBeDefined()
    })
    expect(screen.getByText('Te recomiendo Frieren')).toBeDefined()
    expect(mockGetConversation).toHaveBeenCalledWith('conv-1')
  })

  it('avisa al abrir una conversación recortada y deja de avisar al empezar otra', async () => {
    mockGetConversation.mockResolvedValue(makeDetail(true) as never)
    renderPage()

    fireEvent.click(await screen.findByText('Recomendaciones de anime'))
    expect(await screen.findByText(/solo ves los mensajes más recientes/)).toBeDefined()

    fireEvent.click(screen.getByRole('button', { name: /nueva conversación/i }))
    await waitFor(() =>
      expect(screen.queryByText(/solo ves los mensajes más recientes/)).toBeNull()
    )
  })

  it('no avisa si la conversación se abre entera', async () => {
    mockGetConversation.mockResolvedValue(makeDetail() as never)
    renderPage()

    fireEvent.click(await screen.findByText('Recomendaciones de anime'))
    await screen.findByText('Te recomiendo Frieren')
    expect(screen.queryByText(/solo ves los mensajes más recientes/)).toBeNull()
  })

  it('en móvil la lista se abre con el botón del encabezado y se cierra al elegir una conversación', async () => {
    mockGetConversation.mockResolvedValue(makeDetail() as never)

    renderPage()

    // Cerrada por defecto: el cajón móvil no está en el DOM.
    expect(screen.queryByRole('dialog', { name: 'Conversaciones' })).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: 'Abrir conversaciones' }))
    const drawer = await screen.findByRole('dialog', { name: 'Conversaciones' })

    // Al elegir una conversación dentro del cajón, este se cierra.
    fireEvent.click(await within(drawer).findByText('Recomendaciones de anime'))
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Conversaciones' })).toBeNull()
    })
    expect(mockGetConversation).toHaveBeenCalledWith('conv-1')
  })

  it('borrar una conversación pide confirmación y la elimina', async () => {
    mockDeleteConversation.mockResolvedValue(undefined)
    renderPage()

    fireEvent.click(await screen.findByText('Recomendaciones de anime'))
    fireEvent.click(await screen.findByLabelText('Eliminar conversación Recomendaciones de anime'))

    // Diálogo de confirmación visible.
    expect(screen.getByText('¿Eliminar esta conversación?')).toBeDefined()
    fireEvent.click(screen.getByText('Eliminar'))

    await waitFor(() => expect(mockDeleteConversation).toHaveBeenCalledWith('conv-1'))
  })

  it('muestra error inline si el stream falla', async () => {
    mockStreamChat.mockImplementation(async function* () {
      yield { type: 'error', message: 'AI service not configured' }
    })

    renderPage()

    fireEvent.click(await screen.findByText('¿Qué animes salen esta temporada?'))

    await waitFor(() => {
      expect(screen.getByText('AI service not configured')).toBeDefined()
    })
  })
})
