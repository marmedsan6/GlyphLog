import { formatAmount } from '@/utils/tracking'
import { formatRating, formatVotes, getJustWatchUrl, getProviderName } from '@/utils/entry-details'
import type { EntryDetails, EntryResponse } from '@/types'
import { DetailBlock, OutLink } from './detail-block'
import { NextEpisode } from './next-episode'

interface SummaryTabProps {
  entry: EntryResponse
  details: EntryDetails | undefined
}

const RATING_CLASS = 'min-w-[112px] rounded-[4px] border border-border bg-card p-3'

// Cada nota en su escala y con su fuente. No se calcula ninguna media.
function Ratings({ entry, details }: { entry: EntryResponse; details: EntryDetails }) {
  return (
    <DetailBlock title="Notas">
      <ul className="flex flex-wrap gap-2">
        <li className={RATING_CLASS}>
          <span className="block font-display text-xl font-extrabold">
            {entry.rating != null ? `${formatAmount(entry.rating)} / 10` : '—'}
          </span>
          <span className="text-[13px] text-muted-foreground">Tu nota</span>
        </li>
        {details.ratings.map((rating) => (
          <li key={rating.provider}>
            <a
              href={rating.attribution.source_url}
              target="_blank"
              rel="noopener noreferrer"
              className={`block h-full hover:border-foreground/30 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${RATING_CLASS}`}
            >
              <span className="block font-display text-xl font-extrabold">
                {formatRating(rating)}
              </span>
              <span className="block text-[13px] text-muted-foreground">
                {getProviderName(rating)}
              </span>
              {formatVotes(rating) && (
                <span className="block text-xs text-muted-foreground">{formatVotes(rating)}</span>
              )}
            </a>
          </li>
        ))}
      </ul>
      {details.pages.length > 0 && (
        <div className="flex flex-wrap gap-2">
          {details.pages.map((page) => (
            <OutLink key={page.url} href={page.url}>
              Ver en {page.name}
            </OutLink>
          ))}
        </div>
      )}
    </DetailBlock>
  )
}

function Watch({ entry, details }: SummaryTabProps) {
  const watch = details?.watch
  if (entry.type === 'manga' || (!watch && entry.type === 'game')) return null

  return (
    <DetailBlock
      title={entry.type === 'game' ? 'Dónde comprarlo' : 'Dónde verla'}
      attribution={watch?.attribution}
    >
      <div className="flex flex-wrap gap-2">
        {watch?.links.map((link) => (
          <OutLink key={link.url} href={link.url}>
            {link.name}
          </OutLink>
        ))}
        {entry.type !== 'game' && (
          <OutLink href={getJustWatchUrl(entry.title)}>Buscar en JustWatch</OutLink>
        )}
        {watch?.trailer_url && <OutLink href={watch.trailer_url}>Ver tráiler</OutLink>}
      </div>
    </DetailBlock>
  )
}

export function SummaryTab({ entry, details }: SummaryTabProps) {
  const overview = details?.overview

  return (
    <div className="space-y-6">
      {overview?.banner_image && (
        <img
          src={overview.banner_image}
          alt=""
          decoding="async"
          className="h-28 w-full rounded-[4px] bg-muted object-cover md:h-44"
        />
      )}
      {details?.episodes?.new_season != null && <p>Hay temporada {details.episodes.new_season}</p>}
      <NextEpisode episodes={details?.episodes ?? null} />
      {details && (details.ratings.length > 0 || details.pages.length > 0) && (
        <Ratings entry={entry} details={details} />
      )}
      {overview?.synopsis && (
        <DetailBlock title="Sinopsis" attribution={overview.attribution}>
          {overview.synopsis_language !== 'es' && (
            <p className="text-[13px] text-muted-foreground">
              En inglés: el catálogo no la tiene en español.
            </p>
          )}
          <div lang={overview.synopsis_language} className="max-w-[68ch] space-y-3 break-words">
            {overview.synopsis.split(/\n{2,}/).map((paragraph, index) => (
              <p key={index}>{paragraph}</p>
            ))}
          </div>
        </DetailBlock>
      )}
      <Watch entry={entry} details={details} />
    </div>
  )
}
