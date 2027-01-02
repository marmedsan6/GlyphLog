import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import { createEntry, getEntries, getEntry } from '@/services/entry.service'
import * as forum from '@/services/forum.service'
import { getProfile } from '@/services/profile.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { makeProfile } from '@/test/fixtures/profile'
import { httpError } from '@/test/home-page-harness'
import type { EntryListItem, EntryResponse, PaginatedEntryResponse } from '@/types'
import { CommunityPage } from './community.page'
import { EditPostPage } from './edit-post.page'
import { NewPostPage } from './new-post.page'
import { PostPage } from './post.page'

vi.mock('@/lib/env', () => ({ env: { apiUrl: '', apiBaseUrl: '' } }))
vi.mock('@/lib/api-client')
vi.mock('@/services/forum.service')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
vi.mock('@/services/account.service')

const api = vi.mocked(forum)
const now = new Date().toISOString()

const WORK: forum.ForumWork = {
  type: 'manga',
  external_source: 'anilist',
  external_id: '105398',
  title: 'Solo Leveling',
  cover_image: null,
  entry_id: null,
}
const POST: forum.ForumPost = {
  id: 'p1',
  author: { username: 'laura_m', avatar_url: '' },
  own: false,
  section: 'anime_manga',
  title: '¿El manga aporta algo?',
  text: 'Me da pereza repetir ||la isla de Jeju||.',
  work: WORK,
  votes: 8,
  voted: false,
  replies: 2,
  last_reply: { username: 'nora_k', created_at: now },
  created_at: now,
  edited_at: null,
}
const OWN: forum.ForumPost = { ...POST, own: true, author: { username: 'mario', avatar_url: '' } }
const REPLY: forum.ForumReply = {
  id: 'r1',
  author: { username: 'nora_k', avatar_url: '' },
  own: false,
  by_post_author: false,
  text: 'Desde el principio.',
  created_at: now,
  edited_at: null,
}

function summary(post: forum.ForumPost): forum.ForumPostSummary {
  return Object.assign({ ...post, excerpt: 'Me da pereza repetir (spoiler).' }, { text: undefined })
}

function serve(post: forum.ForumPost, replies: forum.ForumReply[] = []): void {
  const page = { total: 1, page: 1, limit: 20, total_pages: 1 }
  api.getForumPosts.mockResolvedValue({ ...page, posts: [summary(post)] })
  api.getForumPost.mockResolvedValue(post)
  api.getForumReplies.mockResolvedValue({ ...page, total: replies.length, replies })
}

function Where() {
  const { pathname, search } = useLocation()
  return <output aria-label="Dirección">{pathname + search}</output>
}

function renderAt(path: string) {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/community" element={<CommunityPage />} />
          <Route path="/community/new" element={<NewPostPage />} />
          <Route path="/community/:id" element={<PostPage />} />
          <Route path="/community/:id/edit" element={<EditPostPage />} />
          <Route path="*" element={null} />
        </Routes>
        <Where />
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
  return userEvent.setup()
}

const location = () => screen.getByRole('status', { name: 'Dirección' })

beforeEach(() => {
  vi.resetAllMocks()
  vi.mocked(getProfile).mockResolvedValue(makeProfile({ username: 'mario', email_verified: true }))
  api.getForumOverview.mockResolvedValue({
    total: 1,
    mine: 0,
    sections: [{ section: 'games', count: 3 }],
    works: [],
  })
})

describe('lista', () => {
  it('el título es el desplegable: cambia de sección y la deja en la dirección', async () => {
    serve(POST)
    const user = renderAt('/community?sort=recent')
    await screen.findByRole('link', { name: POST.title })
    await user.click(screen.getByRole('button', { name: /Comunidad/ }))
    await user.click(await screen.findByRole('menuitemradio', { name: 'Juegos 3' }))

    expect(location()).toHaveTextContent('/community?section=games&sort=recent')
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Juegos')
    await waitFor(() =>
      expect(api.getForumPosts).toHaveBeenLastCalledWith(
        { section: 'games', mine: false, sort: 'recent' },
        1,
        20
      )
    )
    expect(screen.getByRole('link', { name: 'Publicar' })).toHaveAttribute(
      'href',
      '/community/new?section=games'
    )
  })

  it('el voto se ve al momento y se deshace si falla', async () => {
    serve(POST)
    let fail: (error: Error) => void = () => undefined
    api.setForumVote.mockReturnValue(new Promise((_, reject) => (fail = reject)))
    const user = renderAt('/community')
    await user.click(await screen.findByRole('button', { name: /8 votos/ }))

    expect(await screen.findByRole('button', { name: /9 votos/ })).toHaveAttribute(
      'aria-pressed',
      'true'
    )
    expect(api.setForumVote).toHaveBeenCalledWith('p1', true)
    fail(httpError(500, 'Fallo'))
    expect(await screen.findByRole('button', { name: /8 votos/ })).toHaveAttribute(
      'aria-pressed',
      'false'
    )
    expect(screen.getByText('No se ha podido votar')).toBeInTheDocument()
  })

  it('sin correo confirmado dice qué falta en vez de votar', async () => {
    vi.mocked(getProfile).mockResolvedValue(makeProfile({ email_verified: false }))
    serve(POST)
    const user = renderAt('/community')
    await waitFor(() => expect(getProfile).toHaveBeenCalled())
    await user.click(await screen.findByRole('button', { name: /8 votos/ }))
    expect(await screen.findByText('Confirma tu correo para participar')).toBeInTheDocument()
    expect(api.setForumVote).not.toHaveBeenCalled()
  })

  it('lo propio no se vota', async () => {
    serve(OWN)
    renderAt('/community')
    expect(await screen.findByRole('button', { name: '8 votos' })).toBeDisabled()
  })
})

describe('publicación', () => {
  it('no pone un spoiler en la página hasta que se pide', async () => {
    serve(POST)
    const user = renderAt('/community/p1')
    await screen.findByRole('heading', { name: POST.title })
    expect(screen.queryByText(/isla de Jeju/)).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /Spoiler/ }))
    expect(screen.getByText('la isla de Jeju')).toBeInTheDocument()
  })

  it('denuncia una respuesta con su motivo, y lo ajeno no se borra', async () => {
    serve(POST, [REPLY])
    const user = renderAt('/community/p1')
    await user.click(
      await screen.findByRole('button', { name: 'Más opciones de la respuesta de nora_k' })
    )
    expect(screen.queryByRole('menuitem', { name: 'Borrar' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('menuitem', { name: 'Denunciar' }))
    const form = screen.getByRole('group', { name: 'Denunciar esta respuesta' })
    await user.click(within(form).getByRole('button', { name: 'Publicidad o spam' }))
    await user.click(within(form).getByRole('button', { name: 'Enviar denuncia' }))
    expect(api.reportForumReply).toHaveBeenCalledWith('r1', 'spam')
  })

  it('al borrar la propia avisa de las respuestas y vuelve a la lista', async () => {
    serve(OWN, [REPLY])
    const user = renderAt('/community/p1')
    await user.click(
      await screen.findByRole('button', { name: 'Más opciones de esta publicación' })
    )
    await user.click(screen.getByRole('menuitem', { name: 'Borrar' }))
    expect(await screen.findByText(/Se borran también sus 2 respuestas/)).toBeInTheDocument()
    expect(api.deleteForumPost).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Borrar' }))
    expect(api.deleteForumPost).toHaveBeenCalledWith('p1')
    await waitFor(() => expect(location()).toHaveTextContent(/^\/community$/))
  })

  it('suspendido no escribe ni edita, pero puede borrar lo suyo', async () => {
    vi.mocked(getProfile).mockResolvedValue(
      makeProfile({ username: 'mario', email_verified: true, suspended: true })
    )
    serve(OWN)
    const user = renderAt('/community/p1')
    expect(await screen.findByText('Tu cuenta está suspendida')).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Más opciones de esta publicación' }))
    expect(screen.queryByRole('menuitem', { name: 'Editar' })).not.toBeInTheDocument()
    expect(screen.getByRole('menuitem', { name: 'Borrar' })).toBeInTheDocument()
  })

  it('al llegar al límite no se pierde la respuesta escrita', async () => {
    serve(POST)
    api.createForumReply.mockRejectedValue(httpError(429, 'Demasiadas peticiones'))
    const user = renderAt('/community/p1')
    const field = await screen.findByRole('textbox', { name: 'Tu respuesta' })
    await user.type(field, 'Hola')
    await user.click(screen.getByRole('button', { name: 'Responder' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('límite de 20 respuestas por hora')
    expect(field).toHaveValue('Hola')
  })

  it('añade la obra enlazada a pendientes', async () => {
    serve(POST)
    const user = renderAt('/community/p1')
    await user.click(await screen.findByRole('button', { name: 'Añadir a pendientes' }))
    expect(vi.mocked(createEntry).mock.calls[0][0]).toEqual({
      title: 'Solo Leveling',
      type: 'manga',
      status: 'plan_to_watch',
      external_source: 'anilist',
      external_id: '105398',
    })
  })

  it.each([404, 422])('con un %i dice que ya no está', async (status) => {
    api.getForumPost.mockRejectedValue(httpError(status, 'No existe'))
    renderAt('/community/p1')
    expect(await screen.findByText('Esta publicación ya no está')).toBeInTheDocument()
  })
})

describe('escribir', () => {
  it('pide sección y título, enlaza una obra y abre lo publicado', async () => {
    serve(OWN)
    const found = [
      { id: 'e1', title: 'Hades', type: 'game', cover_image: null, external_id: '1' },
      { id: 'e2', title: 'Hades a mano', type: 'game', cover_image: null, external_id: null },
    ] as EntryResponse[]
    // La lista no trae el vínculo con el catálogo; la entrada suelta, sí.
    vi.mocked(getEntries).mockResolvedValue({
      entries: found.map(({ external_id: _, ...entry }) => entry) as EntryListItem[],
    } as PaginatedEntryResponse)
    vi.mocked(getEntry).mockImplementation(
      async (id) => found.find((entry) => entry.id === id) as EntryResponse
    )
    api.createForumPost.mockResolvedValue(OWN)
    const user = renderAt('/community/new')
    await user.click(await screen.findByRole('button', { name: 'Publicar' }))
    expect(screen.getAllByText('Elige una sección').length).toBeGreaterThan(1)

    await user.click(screen.getByRole('button', { name: /^Sección/ }))
    await user.click(await screen.findByRole('menuitemradio', { name: 'Juegos' }))
    await user.type(screen.getByRole('textbox', { name: 'Título' }), ' Hades ')
    await user.type(screen.getByRole('textbox', { name: 'Obra (opcional)' }), 'had')
    const results = within(await screen.findByRole('list', { name: 'Obras de tu colección' }))
    await user.click(results.getByRole('button', { name: /Hades a mano/ }))
    expect(await screen.findByText('Esa obra no está vinculada al catálogo')).toBeInTheDocument()
    await user.click(results.getByRole('button', { name: /Hades ?Juego/ }))
    await screen.findByRole('button', { name: 'Quitar Hades' })
    await user.click(screen.getByRole('button', { name: 'Publicar' }))

    expect(api.createForumPost).toHaveBeenCalledWith({
      section: 'games',
      title: 'Hades',
      text: '',
      entry_id: 'e1',
      keep_work: false,
    })
    await waitFor(() => expect(location()).toHaveTextContent('/community/p1'))
  })

  it('al llegar al límite conserva lo escrito', async () => {
    api.createForumPost.mockRejectedValue(httpError(429, 'Demasiadas peticiones'))
    const user = renderAt('/community/new?section=questions')
    await user.type(await screen.findByRole('textbox', { name: 'Título' }), 'Otra más')
    await user.click(screen.getByRole('button', { name: 'Publicar' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('límite de 5 publicaciones por hora')
    expect(screen.getByRole('textbox', { name: 'Título' })).toHaveValue('Otra más')
  })

  it('al editar conserva la obra aunque no esté en la colección, y se puede quitar', async () => {
    serve(OWN)
    api.updateForumPost.mockResolvedValue(OWN)
    const user = renderAt('/community/p1/edit')
    await user.click(await screen.findByRole('button', { name: 'Guardar' }))
    expect(api.updateForumPost).toHaveBeenLastCalledWith(
      'p1',
      expect.objectContaining({ entry_id: null, keep_work: true })
    )
    await user.click(
      await screen.findByRole('button', { name: 'Más opciones de esta publicación' })
    )
    await user.click(screen.getByRole('menuitem', { name: 'Editar' }))
    await user.click(await screen.findByRole('button', { name: 'Quitar Solo Leveling' }))
    await user.click(screen.getByRole('button', { name: 'Guardar' }))
    expect(api.updateForumPost).toHaveBeenLastCalledWith(
      'p1',
      expect.objectContaining({ entry_id: null, keep_work: false })
    )
  })

  it('la ajena no se edita', async () => {
    serve(POST)
    renderAt('/community/p1/edit')
    await waitFor(() => expect(location()).toHaveTextContent(/^\/community\/p1$/))
  })
})
