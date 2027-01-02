import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import { useComments } from '@/hooks/useComments'
import * as community from '@/services/community.service'
import { updateProfile } from '@/services/profile.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { makeProfile } from '@/test/fixtures/profile'
import type { EntryResponse, EntryType } from '@/types'
import { CommentsTab } from './comments-tab'

vi.mock('@/lib/env', () => ({ env: { apiUrl: '', apiBaseUrl: '' } }))
vi.mock('@/services/community.service')
vi.mock('@/services/profile.service')
vi.mock('@/services/account.service')

const api = vi.mocked(community)

const laura: community.Comment = {
  id: 'c1',
  author: { username: 'laura_m', avatar_url: '' },
  recommended: true,
  text: 'Al final ||muere Ace||.',
  progress: 148,
  progress_unit: 'episodes',
  created_at: new Date().toISOString(),
  edited_at: null,
}
const mine: community.Comment = {
  ...laura,
  id: 'c0',
  author: { username: 'mario', avatar_url: '' },
  recommended: false,
  text: 'Se me hace lenta',
}

function serve(page: Partial<community.CommentPage>): void {
  api.getComments.mockResolvedValue({
    own: null,
    comments: [],
    total: 0,
    page: 1,
    limit: 20,
    total_pages: 1,
    blocker: null,
    ...page,
  })
}

function Tab({ type }: { type: EntryType }) {
  const entry = { id: 'e1', type, external_id: '1', updated_at: 'x' } as EntryResponse
  return <CommentsTab entry={entry} query={useComments(entry)} />
}

function renderTab(type: EntryType = 'anime') {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter>
        <Tab type={type} />
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
  return userEvent.setup()
}

// Los avisos emergentes también son `listitem`, y duran de un test a otro.
const findComment = async () =>
  within(await screen.findByRole('list', { name: 'Comentarios' })).getByRole('listitem')

beforeEach(() => vi.resetAllMocks())

describe('CommentsTab', () => {
  it('no pone un spoiler en la página hasta que se pide', async () => {
    serve({ comments: [laura], total: 1 })
    const user = renderTab()
    const item = await findComment()
    expect(item).toHaveTextContent('148 episodios, ahora')
    expect(item).toHaveTextContent('Recomendada')
    expect(item).not.toHaveTextContent('muere Ace')
    await user.click(within(item).getByRole('button', { name: /Spoiler/ }))
    expect(item).toHaveTextContent('Al final muere Ace.')
    expect(screen.getByText('muere Ace')).toHaveFocus()
  })

  it('tapa el trozo seleccionado y lo publica', async () => {
    serve({})
    const user = renderTab()
    const field = await screen.findByRole<HTMLTextAreaElement>('textbox', {
      name: 'Tu comentario',
    })
    await user.type(field, 'Al final muere Ace')
    await user.click(screen.getByRole('button', { name: 'Publicar' }))
    expect(await screen.findByText('Di si la recomiendas')).toBeInTheDocument()
    expect(api.saveComment).not.toHaveBeenCalled()

    field.setSelectionRange(9, 18)
    await user.click(screen.getByRole('button', { name: 'Tapar spoiler' }))
    expect(field).toHaveValue('Al final ||muere Ace||')
    expect(screen.getByText('Así lo verán los demás:')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Sí' }))
    await user.click(screen.getByRole('button', { name: 'Publicar' }))
    expect(api.saveComment).toHaveBeenCalledWith('e1', {
      recommended: true,
      text: 'Al final ||muere Ace||',
    })
  })

  it('el propio se edita y se borra, pero no se denuncia', async () => {
    serve({ own: mine, total: 1 })
    const user = renderTab()
    const item = await findComment()
    expect(within(item).queryByRole('button', { name: 'Denunciar' })).not.toBeInTheDocument()
    await user.click(within(item).getByRole('button', { name: 'Editar' }))
    expect(screen.getByRole('textbox')).toHaveValue('Se me hace lenta')
    expect(screen.getByRole('button', { name: 'No' })).toHaveAttribute('aria-pressed', 'true')
    await user.click(screen.getByRole('button', { name: 'Cancelar' }))

    await user.click(screen.getByRole('button', { name: 'Borrar' }))
    expect(api.deleteComment).not.toHaveBeenCalled()
    await user.click(
      within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Borrar' })
    )
    expect(api.deleteComment).toHaveBeenCalledWith('e1')
  })

  it('denuncia con un motivo', async () => {
    serve({ comments: [laura], total: 1 })
    const user = renderTab()
    await user.click(await screen.findByRole('button', { name: 'Denunciar' }))
    await user.click(screen.getByRole('button', { name: 'Enviar denuncia' }))
    expect(api.reportComment).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Destripa la historia sin avisar' }))
    await user.click(screen.getByRole('button', { name: 'Enviar denuncia' }))
    expect(api.reportComment).toHaveBeenCalledWith('c1', 'spoiler')
    expect(await screen.findByText('Denuncia enviada. La revisaremos')).toBeInTheDocument()
  })

  it.each([
    ['anime', { minimum: 3, missing: 1, unit: 'episodes' }, 'Te falta 1 episodio para comentar'],
    ['game', { minimum: 2, missing: 1.5, unit: 'hours' }, 'Te faltan 1,5 horas para comentar'],
    ['movie', {}, 'Podrás comentar cuando la marques como vista'],
    ['game', {}, 'Podrás comentar cuando la termines'],
  ] as const)('en %s dice lo que falta para comentar', async (type, rest, text) => {
    serve({
      blocker: { reason: 'progress', minimum: null, missing: null, unit: null, ...rest },
      comments: [laura],
    })
    renderTab(type)
    expect(await screen.findByText(text)).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument()
    expect(await findComment()).toBeInTheDocument()
  })

  it('sin nombre de usuario se elige ahí mismo y ya se puede escribir', async () => {
    serve({ blocker: { reason: 'username', minimum: null, missing: null, unit: null } })
    vi.mocked(updateProfile).mockResolvedValue(makeProfile())
    const user = renderTab()
    const field = await screen.findByRole('textbox', { name: 'Elige tu nombre de usuario' })
    await user.type(field, 'señor x{Enter}')
    expect(screen.getByRole('alert')).toHaveTextContent('letras sin tilde')
    expect(updateProfile).not.toHaveBeenCalled()

    serve({})
    await user.clear(field)
    await user.type(field, 'mario_m{Enter}')
    expect(vi.mocked(updateProfile).mock.calls[0][0]).toEqual({ username: 'mario_m' })
    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: 'Tu comentario' })).toBeInTheDocument()
    )
  })
})
