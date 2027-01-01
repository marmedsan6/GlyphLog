import { describe, expect, it, vi, beforeEach } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { ChatWidget } from './chat-widget'
import { streamChat } from '@/services/ai.service'

vi.mock('@/services/ai.service', () => ({
  streamChat: vi.fn(),
}))

const mockStreamChat = vi.mocked(streamChat)

function renderWidget() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <ChatWidget />
    </QueryClientProvider>
  )
}

describe('ChatWidget', () => {
  beforeEach(() => {
    mockStreamChat.mockReset()
  })

  it('está cerrado por defecto y abre el panel al hacer clic', async () => {
    renderWidget()

    expect(screen.queryByText('GlyphAI')).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))

    expect(await screen.findByRole('heading', { name: 'GlyphAI' }, { timeout: 5000 })).toBeVisible()
    expect(screen.getByLabelText('Mensaje para GlyphAI')).toBeVisible()
  })

  it('muestra la conversación con streaming al enviar un mensaje', async () => {
    mockStreamChat.mockImplementation(async function* () {
      yield { type: 'delta', delta: 'Te recomiendo ' }
      yield { type: 'delta', delta: 'Frieren' }
      yield { type: 'done' }
    })

    renderWidget()
    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))

    const input = await screen.findByLabelText('Mensaje para GlyphAI')
    fireEvent.change(input, { target: { value: '¿Qué anime me recomiendas?' } })
    fireEvent.click(screen.getByRole('button', { name: 'Enviar mensaje' }))

    await waitFor(() => {
      expect(screen.getByText('¿Qué anime me recomiendas?')).toBeDefined()
    })
    await waitFor(() => {
      expect(screen.getByText('Te recomiendo Frieren')).toBeDefined()
    })
    fireEvent.click(screen.getByRole('button', { name: 'Cerrar chat GlyphAI' }))
    expect(screen.queryByText('Te recomiendo Frieren')).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))
    expect(await screen.findByText('Te recomiendo Frieren')).toBeVisible()
  })

  it('muestra el error inline si el servicio falla', async () => {
    mockStreamChat.mockImplementation(async function* () {
      yield { type: 'error', message: 'AI service not configured' }
    })

    renderWidget()
    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))

    const input = await screen.findByLabelText('Mensaje para GlyphAI')
    fireEvent.change(input, { target: { value: 'hola' } })
    fireEvent.click(screen.getByRole('button', { name: 'Enviar mensaje' }))

    await waitFor(() => {
      expect(screen.getByText('AI service not configured')).toBeDefined()
    })
  })

  it('conserva el texto y enlaza al asistente propio si se agota el presupuesto', async () => {
    mockStreamChat.mockImplementation(async function* () {
      yield { type: 'delta', delta: 'Respuesta parcial' }
      yield { type: 'error', message: 'En pausa', code: 'glyphai_paused' }
    })

    renderWidget()
    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))
    const input = await screen.findByLabelText('Mensaje para GlyphAI')
    fireEvent.change(input, { target: { value: 'hola' } })
    fireEvent.click(screen.getByRole('button', { name: 'Enviar mensaje' }))

    expect(await screen.findByRole('link')).toHaveAttribute('href', '/glyphai/connect')
    expect(screen.getByText('Respuesta parcial')).toBeVisible()
  })

  it('no envía mensajes vacíos', async () => {
    renderWidget()
    fireEvent.click(screen.getByRole('button', { name: 'Abrir chat GlyphAI' }))

    const sendButton = await screen.findByRole('button', { name: 'Enviar mensaje' })
    expect((sendButton as HTMLButtonElement).disabled).toBe(true)
    expect(mockStreamChat).not.toHaveBeenCalled()
  })
})
