import { airedCount, seasonPosition } from '@/utils/series-progress'
import { ChevronRight } from 'lucide-react'
import { cn } from '@/lib/utils'
import type { EntrySaver } from '@/lib/entry-saver'
import { getEpisodeCount, getEpisodeRanges } from '@/utils/entry-details'
import type { EntryDetails, EntryResponse } from '@/types'
import { DetailBlock } from './detail-block'
import { NextEpisode } from './next-episode'

interface EpisodesTabProps {
  entry: EntryResponse
  details: EntryDetails | undefined
  saver: EntrySaver
  onRate: () => void
}

const SUMMARY =
  'flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-[3px] text-sm font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden'

export function EpisodesTab({ entry, details, saver, onRate }: EpisodesTabProps) {
  const current = entry.current_progress ?? 0
  const count = getEpisodeCount(entry, details)
  const seasons = entry.seasons
  const aired = airedCount(seasons) ?? details?.episodes?.aired ?? count
  const position = seasonPosition(current, seasons)
  const ranges = getEpisodeRanges(count)
  const next = Math.min(count, Math.floor(current) + 1)

  // Pulsar el último visto lo desmarca; cualquier otro marca hasta ahí.
  function handleClick(episode: number) {
    const watched = saver.view(entry).current_progress ?? 0
    const value = entry.type === 'anime' && episode === watched ? episode - 1 : episode
    saver.change(entry, { current_progress: value }, { onRate })
  }

  function renderRange([from, to]: [number, number], offset = 0, emitted = aired) {
    return (
      <div className="grid grid-cols-[repeat(auto-fill,minmax(44px,1fr))] gap-1.5">
        {Array.from({ length: to - from + 1 }, (_, index) => {
          const episode = from + index
          const seen = episode <= current
          const unaired = seasons?.length
            ? episode - offset > emitted || episode > aired
            : !seen && episode > aired
          return (
            <button
              key={episode}
              type="button"
              disabled={unaired}
              aria-label={`Episodio ${episode - offset}${seen ? ', visto' : unaired ? ', sin emitir' : ''}`}
              onClick={() => handleClick(episode)}
              className={cn(
                'min-h-11 touch-manipulation rounded-[3px] border text-[13px] font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                seen
                  ? 'border-foreground bg-foreground text-background'
                  : 'border-border bg-card hover:border-foreground/30',
                episode === next && !seen && !unaired && 'border-2 border-primary',
                unaired && 'border-dashed bg-transparent font-normal text-muted-foreground'
              )}
            >
              {episode - offset}
            </button>
          )
        })}
      </div>
    )
  }

  return (
    <div className="space-y-6">
      <NextEpisode episodes={details?.episodes ?? null} />
      <DetailBlock title="Episodios" attribution={details?.episodes?.attribution}>
        <p className="text-[13px] text-muted-foreground">
          Pulsa uno para marcar hasta ahí.
          {aired < count && ' Los de borde discontinuo aún no se han emitido.'}
        </p>
        {seasons?.length
          ? seasons.map((season, index) => {
              const offset = seasons.slice(0, index).reduce((sum, s) => sum + s.episodes, 0)
              return (
                <details
                  key={season.number}
                  open={position?.season === season.number}
                  className="group"
                >
                  <summary className={SUMMARY}>
                    <ChevronRight
                      className="h-4 w-4 transition-transform group-open:rotate-90"
                      aria-hidden="true"
                    />
                    Temporada {season.number}
                    {season.episodes > 0 && (
                      <span className="font-normal text-muted-foreground">
                        {Math.min(season.episodes, Math.max(0, Math.floor(current) - offset))} de{' '}
                        {season.episodes} vistos
                      </span>
                    )}
                  </summary>
                  {season.episodes ? (
                    renderRange([offset + 1, offset + season.episodes], offset, season.aired)
                  ) : (
                    <p className="text-sm text-muted-foreground">Sin episodios anunciados</p>
                  )}
                </details>
              )
            })
          : ranges.length === 1
            ? renderRange(ranges[0])
            : ranges.map(([from, to]) => (
                <details key={from} open={next >= from && next <= to} className="group">
                  <summary className={SUMMARY}>
                    <ChevronRight
                      className="h-4 w-4 transition-transform group-open:rotate-90"
                      aria-hidden="true"
                    />
                    Del {from} al {to}
                    <span className="font-normal text-muted-foreground">
                      {Math.min(to, Math.max(from - 1, Math.floor(current))) - from + 1} de{' '}
                      {to - from + 1} vistos
                    </span>
                  </summary>
                  <div className="pt-2">{renderRange([from, to])}</div>
                </details>
              ))}
      </DetailBlock>
    </div>
  )
}
