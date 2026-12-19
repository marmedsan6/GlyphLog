import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { HomeActionsProvider } from './home-actions'
import { useHomeActions, type HomeNoticeContent } from './home-actions-context'

function Trigger({ notice }: { notice: HomeNoticeContent }) {
  const { showNotice } = useHomeActions()
  return (
    <button type="button" onClick={() => showNotice(notice)}>
      Avisar
    </button>
  )
}

function renderWith(notice: HomeNoticeContent) {
  render(
    <MemoryRouter>
      <HomeActionsProvider>
        <Trigger notice={notice} />
      </HomeActionsProvider>
    </MemoryRouter>
  )
  fireEvent.click(screen.getByRole('button', { name: 'Avisar' }))
}

describe('HomeActionsProvider notice', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('closes a plain notice by itself after 8 seconds', () => {
    renderWith({ message: 'Ya estaba en tu biblioteca' })
    expect(screen.getByRole('status')).toHaveTextContent('Ya estaba en tu biblioteca')

    act(() => {
      vi.advanceTimersByTime(8100)
    })

    expect(screen.getByRole('status')).toBeEmptyDOMElement()
  })

  it('keeps a notice with a link until the user closes it', () => {
    renderWith({
      message: 'Para guardarlo necesitas una cuenta.',
      link: { to: '/register', label: 'Crear cuenta' },
    })

    act(() => {
      vi.advanceTimersByTime(60_000)
    })
    expect(screen.getByRole('link', { name: 'Crear cuenta' })).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Cerrar aviso' }))
    expect(screen.getByRole('status')).toBeEmptyDOMElement()
  })
})
