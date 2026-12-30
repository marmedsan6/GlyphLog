import { episodeLabel } from '@/utils/series-progress'
import { CalendarClock } from 'lucide-react'
import { useNow } from '@/hooks/useNow'
import { formatAiringDate, formatCountdown } from '@/utils/entry-details'
import type { EntryDetails } from '@/types'

export function NextEpisode({ episodes }: { episodes: EntryDetails['episodes'] }) {
  const now = useNow()
  if (!episodes?.next_airs_at || episodes.next_number == null) return null
  const airsAt = new Date(episodes.next_airs_at)
  const countdown = formatCountdown(airsAt, now)
  if (!countdown) return null

  return (
    <p className="flex items-start gap-2 rounded-[4px] border border-border bg-card p-3 text-sm">
      <CalendarClock className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
      <span>
        <span className="font-semibold">
          {episodes.seasons?.length
            ? episodeLabel(episodes.next_number, episodes.seasons)
            : 'El episodio ' + episodes.next_number}{' '}
          sale {countdown}
        </span>
        <span className="block text-muted-foreground">
          <time dateTime={episodes.next_airs_at}>{formatAiringDate(airsAt)}</time>
        </span>
      </span>
    </p>
  )
}
