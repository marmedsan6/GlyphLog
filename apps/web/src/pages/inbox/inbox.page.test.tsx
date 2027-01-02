import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import {
  getInbox,
  getInboxScreenshot,
  liftSuspension,
  markInboxDone,
  resolveForumReport,
  resolveReport,
  type ForumInboxReport,
  type InboxItem,
  type InboxReport,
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

const EMPTY = { items: [], reports: [], forum_reports: [], suspended: [] }
const REPORT: InboxReport = {
  id: 'r1',
  author: { username: 'pepe_99', avatar_url: '' },
  texts: ['Ya está corregido', 'Sois todos unos ||inútiles||'],
  reasons: ['insults', 'spoiler'],
  reporters: 2,
  work_title: 'Hunter x Hunter',
  work_type: 'anime',
  entry_id: 'e1',
  comment_exists: true,
  created_at: new Date().toISOString(),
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
    vi.mocked(getInbox).mockImplementation(async () => ({ ...EMPTY, items }))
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
    vi.mocked(getInbox).mockRejectedValue(
      httpError(403, 'El buzón solo lo puede ver quien administra')
    )
    renderPage()
    expect(await screen.findByText(/solo lo puede ver quien administra/)).toBeInTheDocument()
    expect(screen.queryByRole('list', { name: 'Mensajes' })).not.toBeInTheDocument()
  })

  it('un correo no puede añadir destinatarios al borrador', async () => {
    const email = 'a?bcc=otro@example.com&body=x@example.com'
    vi.mocked(getInbox).mockResolvedValue({ ...EMPTY, items: [{ ...BUG, email }] })
    renderPage()
    const link = await screen.findByRole('link', { name: email })
    expect(new URL(link.getAttribute('href') ?? '').search).toBe('')
  })

  it('suspende desde una denuncia solo tras confirmarlo, y deja quitar la suspensión', async () => {
    const user = userEvent.setup()
    const suspended = [
      {
        user_id: 'u1',
        username: 'pepe_99',
        avatar_url: '',
        suspended_at: new Date().toISOString(),
      },
    ]
    vi.mocked(getInbox).mockResolvedValueOnce({ ...EMPTY, reports: [REPORT] })
    vi.mocked(getInbox).mockResolvedValue({ ...EMPTY, suspended })
    renderPage()

    const row = await screen.findByRole('listitem')
    expect(row).toHaveTextContent('Denuncia, 2 personas, ahora')
    expect(row).toHaveTextContent('Insultos o acoso y Destripa la historia sin avisar')
    expect(row).toHaveTextContent('Antes de editarlo: Sois todos unos ||inútiles||')
    expect(within(row).getByRole('link', { name: 'Hunter x Hunter' })).toHaveAttribute(
      'href',
      '/entries/e1?tab=comentarios'
    )
    await user.click(within(row).getByRole('button', { name: 'Suspender cuenta' }))
    expect(resolveReport).not.toHaveBeenCalled()
    await user.click(within(row).getByRole('button', { name: 'Suspender' }))
    expect(resolveReport).toHaveBeenCalledWith(REPORT, 'suspend')

    await user.click(await screen.findByRole('button', { name: 'Quitar la suspensión a pepe_99' }))
    expect(vi.mocked(liftSuspension).mock.calls[0][0]).toBe('u1')
  })

  it('no ofrece borrar un comentario que su autor ya quitó', async () => {
    vi.mocked(getInbox).mockResolvedValue({
      ...EMPTY,
      reports: [{ ...REPORT, comment_exists: false, entry_id: null }],
    })
    renderPage()
    expect(await screen.findByText('Ya no está publicado.')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Borrar comentario' })).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Suspender cuenta' })).toBeInTheDocument()
  })

  it('borra una publicación denunciada y avisa de sus respuestas', async () => {
    const user = userEvent.setup()
    const report: ForumInboxReport = {
      id: 'p1',
      kind: 'post',
      author: { username: 'cine_gratis', avatar_url: '' },
      texts: ['Estrenos GRATIS'],
      reasons: ['spam'],
      reporters: 3,
      post_id: 'p1',
      post_title: 'Estrenos GRATIS',
      post_exists: true,
      exists: true,
      replies: 2,
      created_at: new Date().toISOString(),
    }
    vi.mocked(getInbox).mockResolvedValue({ ...EMPTY, forum_reports: [report] })
    renderPage()
    const row = await screen.findByRole('listitem')
    expect(row).toHaveTextContent('Publicidad o spam, en la publicación Estrenos GRATIS')
    expect(row).toHaveTextContent('Tiene 2 respuestas. Al borrarla se borran también.')
    expect(within(row).getByRole('link')).toHaveAttribute('href', '/community/p1')
    await user.click(within(row).getByRole('button', { name: 'Borrar publicación' }))
    expect(resolveForumReport).toHaveBeenCalledWith(report, 'delete')
  })
})
