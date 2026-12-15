import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { GlyphAIConnectPage, buildMcpConfig } from './glyphai-connect.page'
import { clearAccessToken, setAccessToken } from '@/lib/auth-token'

describe('buildMcpConfig', () => {
  it('apunta al endpoint /mcp del origen con la cabecera Bearer', () => {
    const config = JSON.parse(buildMcpConfig('https://glyphlog.example', 'jwt-123'))

    expect(config.mcpServers.glyphlog).toEqual({
      type: 'http',
      url: 'https://glyphlog.example/mcp',
      headers: { Authorization: 'Bearer jwt-123' },
    })
  })
})

describe('GlyphAIConnectPage', () => {
  const writeText = vi.fn<(text: string) => Promise<void>>()

  beforeEach(() => {
    writeText.mockReset().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    })
  })

  afterEach(() => {
    clearAccessToken()
  })

  it('explica que GlyphAI se usa con la suscripción propia vía MCP', () => {
    render(<GlyphAIConnectPage />)

    expect(
      screen.getByRole('heading', { name: /usa glyphai con tu propio asistente/i })
    ).toBeInTheDocument()
    expect(screen.getByText(`${window.location.origin}/mcp`)).toBeInTheDocument()
  })

  it('no muestra el token en pantalla: el ejemplo lleva un marcador', () => {
    setAccessToken('secret-jwt')
    render(<GlyphAIConnectPage />)

    expect(screen.queryByText(/secret-jwt/)).not.toBeInTheDocument()
    expect(screen.getByText(/<tu_token>/)).toBeInTheDocument()
  })

  it('copia la configuración con el token de la sesión actual', async () => {
    setAccessToken('secret-jwt')
    render(<GlyphAIConnectPage />)

    fireEvent.click(screen.getByRole('button', { name: /copiar configuración/i }))

    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
    const copied = JSON.parse(writeText.mock.calls[0]![0])
    expect(copied.mcpServers.glyphlog.headers.Authorization).toBe('Bearer secret-jwt')
    expect(await screen.findByText(/copiada/i)).toBeInTheDocument()
  })

  it('avisa si el portapapeles falla', async () => {
    setAccessToken('secret-jwt')
    writeText.mockRejectedValue(new Error('denied'))
    render(<GlyphAIConnectPage />)

    fireEvent.click(screen.getByRole('button', { name: /copiar configuración/i }))

    expect(await screen.findByRole('alert')).toHaveTextContent(/no se pudo copiar/i)
  })
})
