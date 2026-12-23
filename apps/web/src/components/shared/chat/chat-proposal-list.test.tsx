import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import type { ChatProposal } from '@/services/ai.service'
import { ChatProposalList } from './chat-proposal-list'

function makeProposal(overrides: Partial<ChatProposal> = {}): ChatProposal {
  return {
    id: 'p1',
    action: 'update',
    status: 'pending',
    title: 'Berserk',
    type: 'manga',
    changes: [{ field: 'rating', before: '10', after: '1' }],
    ...overrides,
  }
}

describe('ChatProposalList', () => {
  it('enseña el valor actual y el nuevo antes de guardar', async () => {
    const onDecide = vi.fn().mockResolvedValue(undefined)
    render(<ChatProposalList proposals={[makeProposal()]} onDecide={onDecide} />)

    const card = screen.getByRole('group', { name: 'Cambio propuesto: Berserk' })
    expect(card).toHaveTextContent('Cambiar Berserk')
    expect(card).toHaveTextContent('Nota10pasa a1')
    expect(onDecide).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))
    await waitFor(() => expect(onDecide).toHaveBeenCalledWith('p1', 'save'))
  })

  it('no ofrece botones si ya se decidió', () => {
    render(
      <ChatProposalList
        proposals={[makeProposal({ status: 'saved' }), makeProposal({ id: 'p2', status: 'discarded' })]}
        onDecide={vi.fn()}
      />
    )
    expect(screen.queryByRole('button')).toBeNull()
    expect(screen.getByText('Guardado en tu colección')).toBeDefined()
    expect(screen.getByText('Descartado')).toBeDefined()
  })

  it('guarda solo las pendientes, en orden, y para en el primer error', async () => {
    const onDecide = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('Ya tienes esta entrada en tu colección'))
    render(
      <ChatProposalList
        proposals={[
          makeProposal({ id: 'a' }),
          makeProposal({ id: 'b', status: 'discarded' }),
          makeProposal({ id: 'c' }),
          makeProposal({ id: 'd' }),
        ]}
        onDecide={onDecide}
      />
    )

    fireEvent.click(screen.getByRole('button', { name: 'Guardar los 3 cambios' }))

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Ya tienes esta entrada en tu colección'
    )
    expect(onDecide.mock.calls.map(([id]) => id)).toEqual(['a', 'c'])
  })
})
