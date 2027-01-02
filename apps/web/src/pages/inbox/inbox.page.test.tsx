import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import {
  getInbox,
  getInboxScreenshot,
  markInboxDone,
  type InboxItem,
} from '@/services/feedback.service'
import { httpError } from '@/test/home-page-harness'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { InboxPage } from './inbox.page'

vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
vi.mock('@/services/feedback.service')
vi.mock('@/lib/env', () => ({ env: { apiBaseUrl: '' } }))

const BUG: InboxItem = {
  id: 'm1',
  kind: 'bug',
  message: 'El botón no responde.',
  username: 'nora_k',
  email: 'nora@example.com',
  page: '/collection',
  user_agent: 'Mozilla/5.0 (X11; Linux x86_64) Gecko/20100101 Firefox/140.0',
  app_version: '2027-01-01T10:00',
  has_screenshot: true,
  created_at: new Date().toISOString(),
}
const IDEA: InboxItem = {
  ...BUG,
  id: 'm2',
  kind: 'missing',
  message: 'Importar de Letterboxd.',
  username: null,
  email: null,
  page: null,
  user_agent: null,
  app_version: null,
  has_screenshot: false,
}

function renderPage() {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter>
        <InboxPage />
      </MemoryRouter>
    </QueryClientProvider>
  )
}

beforeEach(() => vi.clearAllMocks())

describe('InboxPage', () => {
  it('enseña los mensajes, su captura y los quita al marcarlos como hechos', async () => {
    const user = userEvent.setup()
    let items = [BUG, IDEA]
    vi.mocked(getInbox).mockImplementation(async () => items)
    vi.mocked(markInboxDone).mockImplementation(async (id) => {
      items = items.filter((item) => item.id !== id)
    })
    vi.mocked(getInboxScreenshot).mockResolvedValue(new Blob(['x'], { type: 'image/webp' }))
    renderPage()

    const rows = within(await screen.findByRole('list', { name: 'Mensajes' }))
    const [bug, idea] = rows.getAllByRole('listitem')
    expect(bug).toHaveTextContent('Algo falla, nora_k, ahora')
    expect(bug).toHaveTextContent('/collection, Firefox en Linux, versión 2027-01-01T10:00')
    expect(idea).toHaveTextContent('Me falta algo, sin nombre de usuario, ahora')
    expect(within(idea).queryByRole('button', { name: 'Ver captura' })).not.toBeInTheDocument()

    expect(getInboxScreenshot).not.toHaveBeenCalled()
    await user.click(within(bug).getByRole('button', { name: 'Ver captura' }))
    const image = await within(bug).findByRole('img', { name: 'Captura enviada con el mensaje' })
    expect(image).toHaveAttribute('src', expect.stringMatching(/^blob:/))

    await user.click(within(bug).getByRole('button', { name: 'Hecho' }))
    await waitFor(() => expect(screen.queryByText(BUG.message)).not.toBeInTheDocument())
    expect(vi.mocked(markInboxDone).mock.calls[0][0]).toBe('m1')
  })

  it('a otra cuenta le dice por qué no puede verlo', async () => {
    vi.mocked(getInbox).mockRejectedValue(httpError(403, 'El buzón solo lo puede ver quien administra'))
    renderPage()
    expect(await screen.findByText(/solo lo puede ver quien administra/)).toBeInTheDocument()
    expect(screen.queryByRole('list', { name: 'Mensajes' })).not.toBeInTheDocument()
  })

  it('un correo no puede añadir destinatarios al borrador', async () => {
    const email = 'a?bcc=otro@example.com&body=x@example.com'
    vi.mocked(getInbox).mockResolvedValue([{ ...BUG, email }])
    renderPage()
    const link = await screen.findByRole('link', { name: email })
    expect(new URL(link.getAttribute('href') ?? '').search).toBe('')
  })
})
