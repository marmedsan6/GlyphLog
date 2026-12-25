import { Card, CardContent } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { getCoverImageUrl } from '@/utils/cover-image-url'
import { getStatusLabel, getTypeLabel } from '@/utils/entry-labels'
import { formatProgress } from '@/utils/progress-labels'
import { getSeasonLabel } from '@/utils/season-labels'
import { ProgressTimeline } from '@/components/shared/progress-timeline'
import { StatusStamp } from '@/components/shared/status-stamp'
import type { EntryResponse } from '@/types'

export interface EntryDetailViewProps {
  entry: EntryResponse
  onUpdateProgressClick?: () => void
}

export function EntryDetailView({ entry, onUpdateProgressClick }: EntryDetailViewProps) {
  const coverUrl = getCoverImageUrl(entry.cover_image)

  return (
    <div className="space-y-6">
      <Card>
        <CardContent className="p-6">
          <div className="grid gap-6 md:grid-cols-[360px_1fr]">
            <div className="relative">
              <div className="relative aspect-[3/4] overflow-hidden rounded-[3px] border border-border bg-muted shadow-card">
                {coverUrl ? (
                  <img
                    src={coverUrl}
                    alt={`Portada de ${entry.title}`}
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <div className="flex h-full w-full flex-col items-center justify-center gap-2 text-muted-foreground">
                    <span className="text-xs">Sin imagen</span>
                  </div>
                )}
                <StatusStamp
                  type={entry.type}
                  status={entry.status}
                  className="absolute right-3 top-3"
                />
              </div>
            </div>

            <div className="space-y-4">
              <div>
                <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight text-foreground">
                  {entry.title}
                </h1>
                <p className="mt-1 text-sm text-muted-foreground">
                  {getTypeLabel(entry.type)} · {getStatusLabel(entry.type, entry.status)}
                </p>
              </div>

              <div className="grid gap-2 sm:grid-cols-2">
                <div className="rounded-[3px] border border-border bg-card/60 p-3">
                  <p className="text-[10px] text-muted-foreground">Puntuación</p>
                  <p className="mt-1 font-display text-lg font-extrabold">
                    {entry.rating != null ? entry.rating : '—'}
                  </p>
                </div>
                <div className="rounded-[3px] border border-border bg-card/60 p-3">
                  <p className="text-[10px] text-muted-foreground">Año</p>
                  <p className="mt-1 font-display text-lg font-extrabold">
                    {entry.year != null ? entry.year : '—'}
                  </p>
                </div>
                {entry.type === 'anime' && (
                  <div className="rounded-[3px] border border-border bg-card/60 p-3">
                    <p className="text-[10px] text-muted-foreground">Temporada</p>
                    <p className="mt-1 font-display text-lg font-extrabold">
                      {entry.season ? getSeasonLabel(entry.season, entry.year) : '—'}
                    </p>
                  </div>
                )}
              </div>

              <div className="flex items-center justify-between gap-4 rounded-[3px] border border-border bg-card/60 p-3">
                <div>
                  <p className="mb-1 text-[10px] text-muted-foreground">Progreso</p>
                  <p className="text-sm font-medium">
                    {formatProgress(
                      entry.current_progress,
                      entry.progress_total,
                      entry.progress_unit
                    )}
                  </p>
                </div>
                {entry.progress_unit && onUpdateProgressClick && (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={onUpdateProgressClick}
                    data-testid="update-progress-button"
                  >
                    Actualizar
                  </Button>
                )}
              </div>

              <div className="rounded-[3px] border border-border bg-card/60 p-3">
                <p className="mb-1 text-[10px] text-muted-foreground">Notas</p>
                <p className="whitespace-pre-wrap text-sm">{entry.notes ?? 'Sin notas'}</p>
              </div>
            </div>
          </div>
        </CardContent>
      </Card>

      {entry.has_history && <ProgressTimeline entryId={entry.id} hasHistory={entry.has_history} />}
    </div>
  )
}
