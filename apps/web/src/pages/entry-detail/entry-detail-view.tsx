import { Pencil } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { TypeTag } from '@/components/shared/library/type-tag'
import { ProgressTimeline } from '@/components/shared/progress-timeline'
import type { EntrySaver } from '@/lib/entry-saver'
import { getStatusLabel, getTypeLabel } from '@/utils/entry-labels'
import { getSeasonLabel } from '@/utils/season-labels'
import { formatAmount, getProgressUnit } from '@/utils/tracking'
import { getProgressUnitLabel } from '@/utils/progress-labels'
import type { EntryResponse } from '@/types'
import { TrackingPanel } from './tracking-panel'

export interface EntryDetailViewProps {
  entry: EntryResponse
  saver: EntrySaver
  onCorrect: () => void
}

function Fact({ label, value }: { label: string; value: string | number }) {
  return (
    <div>
      <dt className="text-[13px] text-muted-foreground">{label}</dt>
      <dd className="font-semibold">{value}</dd>
    </div>
  )
}

export function EntryDetailView({ entry, saver, onCorrect }: EntryDetailViewProps) {
  const unit = getProgressUnitLabel(getProgressUnit(entry))

  return (
    <div className="grid items-start gap-4 md:grid-cols-[300px_minmax(0,1fr)] lg:gap-6">
      <div className="min-w-0 space-y-3">
        <div className="grid grid-cols-[92px_minmax(0,1fr)] items-end gap-3">
          <EntryCover coverImage={entry.cover_image} alt={`Portada de ${entry.title}`} />
          <div className="min-w-0 space-y-1.5">
            <TypeTag type={entry.type} />
            <h1 className="break-words font-display text-[22px] font-extrabold leading-tight text-foreground">
              {entry.title}
            </h1>
            <p className="text-sm text-muted-foreground">
              {getTypeLabel(entry.type)} · {getStatusLabel(entry.type, entry.status)}
            </p>
          </div>
        </div>
        <TrackingPanel entry={entry} saver={saver} />
      </div>

      <div className="min-w-0 space-y-4">
        <Card>
          <CardContent className="space-y-4 p-4">
            <h2 className="font-display text-lg font-extrabold">Datos</h2>
            <dl className="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <Fact label="Año" value={entry.year ?? '—'} />
              {entry.type === 'anime' && (
                <Fact
                  label="Temporada"
                  value={entry.season ? getSeasonLabel(entry.season, entry.year) : '—'}
                />
              )}
              <Fact
                label={entry.type === 'game' ? 'Duración estimada' : 'Total'}
                value={
                  entry.progress_total != null
                    ? `${formatAmount(entry.progress_total)} ${unit}`
                    : '—'
                }
              />
            </dl>
            <Button
              type="button"
              variant="outline"
              className="h-11"
              onClick={onCorrect}
              data-testid="edit-button"
            >
              <Pencil aria-hidden="true" />
              Corregir datos
            </Button>
          </CardContent>
        </Card>

        {entry.has_history && (
          <ProgressTimeline entryId={entry.id} hasHistory={entry.has_history} />
        )}
      </div>
    </div>
  )
}
