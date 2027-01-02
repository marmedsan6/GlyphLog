import { fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { ThemeProvider } from '@/components/shared/theme-provider'
import type { EntryListItem } from '@/types'
import { OfflineLibraryPage } from './offline-library.page'

function entry(id: string, title: string, changes: Partial<EntryListItem> = {}): EntryListItem {
  return {
    id,
    title,
    type: 'game',
    status: 'completed',
    rating: null,
    year: null,
    cover_image: null,
    current_progress: null,
    progress_total: null,
    created_at: '2026-12-01T10:00:00Z',
    updated_at: '2026-12-01T10:00:00Z',
    release_status: null,
    is_favorite: false,
    ...changes,
  }
}

const ENTRIES = [
  entry('1', 'Zelda', { current_progress: 0 }),
  entry('2', 'Pokémon', { rating: 8.5 }),
  entry('3', 'Frieren', {
    type: 'anime',
    status: 'watching',
    current_progress: 5,
    progress_total: 28,
  }),
]

function renderPage(entries = ENTRIES) {
  const onRetry = vi.fn()
  render(
    <ThemeProvider>
      <OfflineLibraryPage library={{ savedAt: Date.now(), entries }} onRetry={onRetry} />
    </ThemeProvider>
  )
  return onRetry
}

describe('OfflineLibraryPage', () => {
  it('agrupa por estado con su progreso y su nota, y no deja cambiar nada', () => {
    renderPage()
    const watching = screen.getByRole('region', { name: 'En curso 1' })
    expect(within(watching).getByText('5 / 28 ep.')).toBeInTheDocument()
    const completed = screen.getByRole('region', { name: 'Completado 2' })
    const titles = within(completed).getAllByRole('listitem')
    expect(titles[0]).toHaveTextContent('Pokémon')
    expect(titles[0]).toHaveTextContent('8,5')
    expect(within(completed).queryByText('0 h')).not.toBeInTheDocument()
    expect(screen.queryByRole('link')).not.toBeInTheDocument()
    expect(within(watching).queryByRole('button')).not.toBeInTheDocument()
  })

  it('busca sin tildes y avisa si no hay nada', async () => {
    const user = userEvent.setup()
    renderPage()
    const search = screen.getByRole('searchbox', { name: 'Buscar en tu biblioteca' })
    await user.type(search, 'pokemon')
    expect(screen.getAllByRole('listitem')).toHaveLength(1)
    await user.type(search, 'zz')
    expect(screen.getByText('Nada coincide con «pokemonzz».')).toBeInTheDocument()
  })

  it('reintenta a mano y al volver la red', () => {
    const onRetry = renderPage([])
    expect(screen.getByText(/Tu biblioteca estaba vacía/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))
    fireEvent(window, new Event('online'))
    expect(onRetry).toHaveBeenCalledTimes(2)
  })
})
