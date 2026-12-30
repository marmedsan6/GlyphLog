import { useState } from 'react'
import { ArrowRight, Check, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardFooter } from '@/components/ui/card'
import type { ChatProposal, ProposalDecision } from '@/services/ai.service'
import { getApiErrorMessage } from '@/utils/api-errors'
import { getTypeLabel } from '@/utils/entry-labels'
import { formatProposalValue, getProposalFieldLabel } from '@/utils/proposal-format'

export type DecideProposal = (proposalId: string, decision: ProposalDecision) => Promise<void>

interface ChatProposalListProps {
  proposals: ChatProposal[]
  onDecide: DecideProposal
}

/**
 * Cambios que GlyphAI propone en la colección. Nada se guarda hasta que el
 * usuario pulsa Guardar: el modelo puede haber seguido una orden escondida en
 * una nota, así que la tarjeta enseña los datos que calcula la API y no el
 * texto del modelo.
 */
export function ChatProposalList({ proposals, onDecide }: ChatProposalListProps) {
  const [isDeciding, setIsDeciding] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const pending = proposals.filter((proposal) => proposal.status === 'pending')

  async function decide(ids: string[], decision: ProposalDecision): Promise<void> {
    setIsDeciding(true)
    setError(null)
    try {
      // De una en una: si alguna falla, las anteriores quedan guardadas y se ve cuál queda.
      for (const id of ids) await onDecide(id, decision)
    } catch (err) {
      setError(getApiErrorMessage(err, 'No se pudo aplicar el cambio. Inténtalo de nuevo.'))
    } finally {
      setIsDeciding(false)
    }
  }

  return (
    <div className="mt-3 space-y-2">
      {proposals.map((proposal) => (
        <ProposalCard
          key={proposal.id}
          proposal={proposal}
          disabled={isDeciding}
          onDecide={(decision) => void decide([proposal.id], decision)}
        />
      ))}
      {pending.length > 1 && (
        <Button
          size="sm"
          className="w-full"
          disabled={isDeciding}
          onClick={() =>
            void decide(
              pending.map((proposal) => proposal.id),
              'save'
            )
          }
        >
          Guardar los {pending.length} cambios
        </Button>
      )}
      {error && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
    </div>
  )
}

interface ProposalCardProps {
  proposal: ChatProposal
  disabled: boolean
  onDecide: (decision: ProposalDecision) => void
}

function ProposalCard({ proposal, disabled, onDecide }: ProposalCardProps) {
  const isUpdate = proposal.action === 'update'

  return (
    <Card role="group" aria-label={`Cambio propuesto: ${proposal.title}`}>
      <CardContent className="space-y-2 p-3">
        <div className="flex items-start justify-between gap-2">
          <p className="min-w-0 break-words text-sm font-semibold">
            <span className="font-normal text-muted-foreground">
              {isUpdate ? 'Cambiar' : 'Añadir'}
            </span>{' '}
            {proposal.title}
          </p>
          <span className="shrink-0 text-xs text-muted-foreground">
            {getTypeLabel(proposal.type)}
          </span>
        </div>
        <dl className="space-y-1 text-xs">
          {proposal.changes
            .filter((change) => proposal.type !== 'movie' || change.field !== 'progress_total')
            .map((change) => (
              <div key={change.field} className="flex flex-wrap items-baseline gap-x-2">
                <dt className="text-muted-foreground">{getProposalFieldLabel(change.field)}</dt>
                <dd className="flex max-h-40 min-w-0 flex-wrap items-baseline gap-x-1.5 overflow-y-auto whitespace-pre-wrap break-words">
                  {isUpdate && (
                    <>
                      <span className="min-w-0 text-muted-foreground line-through">
                        {formatProposalValue(proposal.type, change.field, change.before)}
                      </span>
                      <span className="sr-only">pasa a</span>
                      <ArrowRight aria-hidden className="h-3 w-3 shrink-0 self-center" />
                    </>
                  )}
                  <span className="min-w-0 font-medium">
                    {formatProposalValue(proposal.type, change.field, change.after)}
                  </span>
                </dd>
              </div>
            ))}
        </dl>
      </CardContent>
      <CardFooter aria-live="polite" className="gap-2 p-3 pt-0">
        {proposal.status === 'pending' ? (
          <>
            <Button size="sm" disabled={disabled} onClick={() => onDecide('save')}>
              <Check className="h-3.5 w-3.5" />
              Guardar
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={disabled}
              onClick={() => onDecide('discard')}
            >
              <X className="h-3.5 w-3.5" />
              Descartar
            </Button>
          </>
        ) : (
          <p className="text-xs text-muted-foreground">
            {proposal.status === 'saved' ? 'Guardado en tu colección' : 'Descartado'}
          </p>
        )}
      </CardFooter>
    </Card>
  )
}
