import { StrictMode } from 'react'
import { QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, useLocation } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { simklService, type SimklPreview, type SimklStatus } from '@/services/simkl.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { SimklPage } from './simkl.page'

vi.mock('@/services/simkl.service')

const service = vi.mocked(simklService)

const connected: SimklStatus = {
  available: true,
  connected: true,
  can_write: true,
  send_changes: false,
  needs_reconnect: false,
  connected_at: '2026-12-29T10:00:00Z',
  last_import_at: null,
  unsent: 0,
}
const disconnected: SimklStatus = {
  ...connected,
  connected: false,
  can_write: false,
  connected_at: null,
}
const preview: SimklPreview = {
  created: [
    {
      type: 'anime',
      external_id: '1',
      title: 'Cowboy Bebop',
      year: 1998,
      state: { status: 'completed', progress: 26, rating: 9 },
    },
  ],
  conflicts: [
    {
      type: 'anime',
      external_id: '20',
      entry_id: '7f7ba7c6-0c3f-4d30-a86a-0f2ab0a5be11',
      title: 'Naruto',
      glyphlog: { status: 'watching', progress: 5, rating: 8 },
      simkl: { status: 'completed', progress: 220, rating: null },
    },
    {
      type: 'anime',
      external_id: '21',
      entry_id: '7f7ba7c6-0c3f-4d30-a86a-0f2ab0a5be12',
      title: 'One Piece',
      glyphlog: { status: 'watching', progress: 100, rating: null },
      simkl: { status: 'on_hold', progress: 90, rating: null },
    },
  ],
  unchanged: 4,
  skipped: [{ title: 'Corto raro', reason: 'No está en AniList' }],
  remaining: 0,
}

function Address() {
  const { pathname, search } = useLocation()
  return <output data-testid="address">{pathname + search}</output>
}

function renderPage(search = '') {
  return render(
    <StrictMode>
      <QueryClientProvider client={createTestQueryClient()}>
        <MemoryRouter initialEntries={[`/profile/simkl${search}`]}>
          <SimklPage />
          <Address />
        </MemoryRouter>
      </QueryClientProvider>
    </StrictMode>
  )
}

beforeEach(() => {
  vi.resetAllMocks()
  service.status.mockResolvedValue(connected)
})

describe('volver de Simkl', () => {
  it('termina la conexión una sola vez y quita el código de la dirección', async () => {
    service.finish.mockResolvedValue(connected)
    renderPage('?code=abc&state=xyz&iss=https%3A%2F%2Fsimkl.com')

    expect(await screen.findByRole('heading', { name: 'Traer mi lista' })).toBeInTheDocument()
    expect(service.finish).toHaveBeenCalledTimes(1)
    expect(service.finish.mock.calls[0][0]).toEqual({
      code: 'abc',
      state: 'xyz',
      iss: 'https://simkl.com',
    })
    expect(screen.getByTestId('address')).toHaveTextContent(/^\/profile\/simkl$/)
  })

  it('si la persona no da permiso lo dice y deja volver a intentarlo', async () => {
    service.status.mockResolvedValue(disconnected)
    renderPage('?error=access_denied&state=xyz')

    expect(await screen.findByRole('button', { name: 'Conectar con Simkl' })).toBeEnabled()
    expect(screen.getByRole('alert')).toHaveTextContent('No has dado permiso en Simkl')
    expect(service.finish).not.toHaveBeenCalled()
  })

  it('si el servidor rechaza el código enseña el motivo', async () => {
    service.status.mockResolvedValue(disconnected)
    service.finish.mockRejectedValue(new Error('La conexión ha caducado.'))
    renderPage('?code=abc&state=xyz&iss=otro')

    expect(await screen.findByRole('alert')).toHaveTextContent('La conexión ha caducado.')
    expect(await screen.findByRole('button', { name: 'Conectar con Simkl' })).toBeEnabled()
  })
})

describe('traer la lista', () => {
  it('no guarda nada hasta confirmar y por defecto manda GlyphLog', async () => {
    const user = userEvent.setup()
    service.preview.mockResolvedValue(preview)
    service.importList.mockResolvedValue({ created: 1, updated: 0, kept: 2 })
    renderPage()

    await user.click(await screen.findByRole('button', { name: 'Ver mi lista de Simkl' }))
    const naruto = await screen.findByRole('group', { name: 'Naruto' })
    expect(within(naruto).getByRole('radio', { name: /GlyphLog/ })).toBeChecked()
    expect(within(naruto).getByText('Completado · 220 episodios · sin nota')).toBeInTheDocument()
    expect(screen.getByText('Corto raro')).toBeInTheDocument()
    expect(service.importList).not.toHaveBeenCalled()

    await user.click(screen.getByRole('button', { name: 'Añadir 1 título' }))
    expect(service.importList.mock.calls[0][0]).toEqual([])
    expect(await screen.findByText('Lista traída.')).toBeInTheDocument()
    expect(screen.queryByRole('group', { name: 'Naruto' })).not.toBeInTheDocument()
  })

  it('usa Simkl solo en los choques elegidos', async () => {
    const user = userEvent.setup()
    service.preview.mockResolvedValue(preview)
    service.importList.mockResolvedValue({ created: 1, updated: 1, kept: 1 })
    renderPage()

    await user.click(await screen.findByRole('button', { name: 'Ver mi lista de Simkl' }))
    await user.click(await screen.findByRole('button', { name: 'Simkl en todos' }))
    expect(screen.getByRole('button', { name: 'Añadir 1 y cambiar 2' })).toBeInTheDocument()
    const naruto = screen.getByRole('group', { name: 'Naruto' })
    await user.click(within(naruto).getByRole('radio', { name: /GlyphLog/ }))
    await user.click(screen.getByRole('button', { name: 'Añadir 1 y cambiar 1' }))

    expect(service.importList.mock.calls[0][0]).toEqual(['7f7ba7c6-0c3f-4d30-a86a-0f2ab0a5be12'])
  })

  it('dice qué es cada título y avisa de lo que falta por buscar', async () => {
    const user = userEvent.setup()
    service.preview.mockResolvedValue({
      ...preview,
      created: [
        {
          type: 'movie',
          external_id: '1',
          title: 'Dune',
          year: 2021,
          state: { status: 'completed', progress: 1, rating: 9 },
        },
        {
          type: 'series',
          external_id: '1',
          title: 'Fundación',
          year: 2021,
          state: { status: 'watching', progress: 7, rating: null },
        },
      ],
      remaining: 35,
    })
    service.importList.mockResolvedValue({ created: 2, updated: 0, kept: 2 })
    renderPage()

    await user.click(await screen.findByRole('button', { name: 'Ver mi lista de Simkl' }))
    expect(await screen.findByText('Película · Vista · nota 9')).toBeInTheDocument()
    expect(screen.getByText('Serie · Viendo · 7 episodios · sin nota')).toBeInTheDocument()
    expect(screen.getByText(/Quedan 35 series y películas por buscar/)).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Añadir 2 títulos' }))
    expect(await screen.findByText(/2 títulos añadidos/)).toBeInTheDocument()
    expect(screen.getByText(/Quedan 35 series y películas por buscar/)).toBeInTheDocument()
  })

  it('si guardar falla conserva lo elegido para reintentar', async () => {
    const user = userEvent.setup()
    service.preview.mockResolvedValue(preview)
    service.importList.mockRejectedValue(new Error('Vuelve a pedir la lista.'))
    renderPage()

    await user.click(await screen.findByRole('button', { name: 'Ver mi lista de Simkl' }))
    await user.click(await screen.findByRole('button', { name: 'Simkl en todos' }))
    await user.click(screen.getByRole('button', { name: 'Añadir 1 y cambiar 2' }))

    expect(await screen.findByRole('alert')).toHaveTextContent('Vuelve a pedir la lista.')
    expect(screen.getByRole('button', { name: 'Añadir 1 y cambiar 2' })).toBeEnabled()
  })
})

describe('ajustes', () => {
  it('activa el envío de cambios', async () => {
    const user = userEvent.setup()
    service.setSendChanges.mockResolvedValue({ ...connected, send_changes: true })
    renderPage()

    const send = await screen.findByRole('checkbox', { name: /Enviar a Simkl/ })
    expect(send).not.toBeChecked()
    await user.click(send)

    await waitFor(() => expect(send).toBeChecked())
    expect(service.setSendChanges.mock.calls[0][0]).toBe(true)
  })

  it('si activar el envío se hace esperar, lo explica', async () => {
    service.status.mockResolvedValue(connected)
    service.setSendChanges.mockReturnValue(new Promise(() => {}))
    const user = userEvent.setup()
    renderPage()

    await user.click(await screen.findByRole('checkbox', { name: /Enviar a Simkl/ }))
    expect(screen.queryByText(/Está tardando/)).not.toBeInTheDocument()
    expect(await screen.findByText(/Está tardando/, {}, { timeout: 3000 })).toBeInTheDocument()
  })

  it('con permiso de solo lectura no deja activar el envío', async () => {
    service.status.mockResolvedValue({ ...connected, can_write: false })
    renderPage()

    expect(await screen.findByRole('checkbox', { name: /Enviar a Simkl/ })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Volver a conectar' })).toBeEnabled()
  })

  it('avisa de lo que Simkl no ha aceptado', async () => {
    service.status.mockResolvedValue({ ...connected, send_changes: true, unsent: 2 })
    renderPage()

    expect(await screen.findByText(/Hay 2 títulos cuyo último cambio/)).toBeInTheDocument()
  })

  it('pide confirmación antes de desconectar', async () => {
    const user = userEvent.setup()
    service.disconnect.mockResolvedValue()
    renderPage()

    await user.click(await screen.findByRole('button', { name: 'Desconectar Simkl' }))
    expect(service.disconnect).not.toHaveBeenCalled()
    service.status.mockResolvedValue(disconnected)
    await user.click(screen.getByRole('button', { name: 'Desconectar' }))

    expect(await screen.findByRole('button', { name: 'Conectar con Simkl' })).toBeInTheDocument()
    expect(service.disconnect).toHaveBeenCalledTimes(1)
  })

  it('si Simkl retiró el permiso solo ofrece volver a conectar o desconectar', async () => {
    service.status.mockResolvedValue({ ...connected, needs_reconnect: true })
    renderPage()

    expect(await screen.findByRole('button', { name: 'Volver a conectar' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'Desconectar Simkl' })).toBeEnabled()
    expect(screen.queryByRole('heading', { name: 'Traer mi lista' })).not.toBeInTheDocument()
  })
})
