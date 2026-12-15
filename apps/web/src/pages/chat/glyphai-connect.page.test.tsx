import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { GlyphAIConnectPage } from './glyphai-connect.page'
import { buildClaudeCommand, buildCodexConfig, buildMcpConfig } from '@/lib/mcp-config'
import { deviceService } from '@/services/device.service'
import { TestQueryProvider } from '@/test/query-client-provider'

vi.mock('@/services/device.service', () => ({
  deviceService: { createAssistantToken: vi.fn() },
}))

const mockCreate = vi.mocked(deviceService.createAssistantToken)

function renderPage() {
  return render(
    <TestQueryProvider>
      <GlyphAIConnectPage />
    </TestQueryProvider>
  )
}

describe('snippets de configuración', () => {
  const origin = 'https://glyphlog.example'

  it('.mcp.json apunta a /mcp con la cabecera Bearer', () => {
    expect(JSON.parse(buildMcpConfig(origin, 'dt_1')).mcpServers.glyphlog).toEqual({
      type: 'http',
      url: 'https://glyphlog.example/mcp',
      headers: { Authorization: 'Bearer dt_1' },
    })
  })

  it('el comando de Claude Code registra el conector HTTP con la cabecera', () => {
    expect(buildClaudeCommand(origin, 'dt_1')).toBe(
      'claude mcp add --transport http --scope user glyphlog https://glyphlog.example/mcp --header "Authorization: Bearer dt_1"'
    )
  })

  it('el bloque de Codex usa url y http_headers', () => {
    expect(buildCodexConfig(origin, 'dt_1')).toBe(
      '[mcp_servers.glyphlog]\nurl = "https://glyphlog.example/mcp"\nhttp_headers = { "Authorization" = "Bearer dt_1" }'
    )
  })
})

describe('GlyphAIConnectPage', () => {
  const writeText = vi.fn<(text: string) => Promise<void>>()

  beforeEach(() => {
    mockCreate.mockReset()
    writeText.mockReset().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  })

  it('antes de crear el token muestra los ejemplos con un marcador', () => {
    renderPage()

    expect(
      screen.getByRole('heading', { name: /usa glyphai con tu propio asistente/i })
    ).toBeInTheDocument()
    expect(screen.getAllByText(/<tu_token>/).length).toBe(3)
  })

  it('crea un token de asistente con el nombre elegido y lo pone en los ejemplos', async () => {
    mockCreate.mockResolvedValue({
      device_token: 'dt_secret',
      device_id: 'id-1',
      device_name: 'Claude del portátil',
    })
    renderPage()

    fireEvent.change(screen.getByLabelText('Nombre'), {
      target: { value: ' Claude del portátil ' },
    })
    fireEvent.click(screen.getByRole('button', { name: /crear token/i }))

    await waitFor(() => expect(mockCreate).toHaveBeenCalledWith('Claude del portátil'))
    expect(await screen.findByRole('status')).toHaveTextContent(/solo se muestra ahora/i)
    expect(screen.queryByText(/<tu_token>/)).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /crear token/i })).not.toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: /copiar claude code/i }))
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith(expect.stringContaining('Bearer dt_secret'))
    )
  })

  it('muestra el error de la API, p. ej. el límite de dispositivos', async () => {
    mockCreate.mockRejectedValue(new Error('Has alcanzado el límite de 5 dispositivos activos.'))
    renderPage()

    fireEvent.click(screen.getByRole('button', { name: /crear token/i }))

    expect(await screen.findByRole('alert')).toBeInTheDocument()
  })

  it('avisa si el portapapeles falla', async () => {
    writeText.mockRejectedValue(new Error('denied'))
    renderPage()

    fireEvent.click(screen.getByRole('button', { name: /copiar codex/i }))

    expect(await screen.findByRole('alert')).toHaveTextContent(/no se pudo copiar/i)
  })
})
