import { formatAmount } from '@/utils/tracking'
import type { EntryDetails, EntryResponse } from '@/types'
import { DetailBlock } from './detail-block'

interface PlaytimeTabProps {
  entry: EntryResponse
  playtime: NonNullable<EntryDetails['playtime']>
}

const GOALS = [
  ['story', 'Historia'],
  ['extras', 'Historia y extras'],
  ['complete', 'Completista'],
] as const

export function PlaytimeTab({ entry, playtime }: PlaytimeTabProps) {
  const played = entry.current_progress ?? 0

  return (
    <DetailBlock title="Cuánto te queda" attribution={playtime.attribution}>
      <ul className="space-y-4">
        {GOALS.map(([goal, label]) => {
          const hours = playtime.hours[goal]
          if (hours == null) return null
          const left = Math.max(0, Math.round((hours - played) * 10) / 10)
          return (
            <li key={goal} className="space-y-1.5">
              <div className="flex flex-wrap justify-between gap-x-4 text-sm">
                <span className="font-semibold">{label}</span>
                <span className="text-muted-foreground">
                  {left > 0
                    ? `Te quedan ${formatAmount(left)} h de ${formatAmount(hours)} h`
                    : `Ya has jugado las ${formatAmount(hours)} h`}
                </span>
              </div>
              <div
                role="progressbar"
                aria-label={label}
                aria-valuemin={0}
                aria-valuemax={hours}
                aria-valuenow={Math.min(played, hours)}
                aria-valuetext={`${formatAmount(played)} de ${formatAmount(hours)} horas`}
                className="h-1.5 overflow-hidden rounded-full bg-muted"
              >
                <div
                  className="h-full bg-primary"
                  style={{ width: `${Math.min(100, (played / hours) * 100)}%` }}
                />
              </div>
            </li>
          )
        })}
      </ul>
    </DetailBlock>
  )
}
