import { getAiringLabel, getCatalogTerm, getRoleLabel } from '@/utils/entry-details'
import { getGenreLabel } from '@/utils/genre-labels'
import { getProgressUnitLabel } from '@/utils/progress-labels'
import { getSeasonLabel } from '@/utils/season-labels'
import { formatAmount, getProgressUnit } from '@/utils/tracking'
import type { EntryDetails, EntryResponse } from '@/types'
import { DetailBlock } from './detail-block'

interface DataTabProps {
  entry: EntryResponse
  details: EntryDetails | undefined
}

type FactRow = [label: string, value: string | number | null | undefined]

const PEOPLE_TITLES = {
  anime: 'Reparto',
  manga: 'Autores',
  game: 'Equipo',
  series: 'Reparto',
  movie: 'Reparto',
}

function Facts({ rows }: { rows: FactRow[] }) {
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-3 sm:grid-cols-3">
      {rows.map(
        ([label, value]) =>
          value != null &&
          value !== '' && (
            <div key={label} className="min-w-0">
              <dt className="text-[13px] text-muted-foreground">{label}</dt>
              <dd className="break-words font-semibold">{value}</dd>
            </div>
          )
      )}
    </dl>
  )
}

export function DataTab({ entry, details }: DataTabProps) {
  const overview = details?.overview
  const people = details?.people
  const isGame = entry.type === 'game'
  const unit = getProgressUnitLabel(getProgressUnit(entry))
  const mine: FactRow[] = [
    ['Año', entry.year ?? '—'],
    [
      'Temporada',
      entry.type === 'anime'
        ? entry.season
          ? getSeasonLabel(entry.season, entry.year)
          : '—'
        : null,
    ],
    [
      isGame ? 'Duración estimada' : 'Total',
      entry.type === 'movie'
        ? null
        : entry.progress_total != null
          ? `${formatAmount(entry.progress_total)} ${unit}`
          : '—',
    ],
  ]
  const catalog: FactRow[] = overview
    ? [
        ['Géneros', overview.genres.map(getGenreLabel).join(', ')],
        ['Formato', overview.format && getCatalogTerm(overview.format)],
        ['Situación', overview.airing && getAiringLabel(overview.airing, entry.type)],
        ['Origen', overview.origin && getCatalogTerm(overview.origin)],
        [
          entry.type === 'movie' ? 'Duración' : 'Duración por episodio',
          overview.minutes && `${overview.minutes} min`,
        ],
        ['Volúmenes', overview.volumes],
        [isGame ? 'Desarrolladora' : 'Estudio', overview.studios.join(', ')],
        ['Dirección', overview.directors.join(', ')],
        ['Editora', overview.publishers.join(', ')],
        ['Plataformas', overview.platforms.join(', ')],
        ['Modos de juego', overview.game_modes.join(', ')],
      ]
    : []

  return (
    <div className="space-y-6">
      <DetailBlock title="En tu biblioteca">
        <Facts rows={mine} />
      </DetailBlock>
      {overview && catalog.some(([, value]) => value != null && value !== '') && (
        <DetailBlock title="La obra" attribution={overview.attribution}>
          <Facts rows={catalog} />
        </DetailBlock>
      )}
      {people && (
        <DetailBlock title={PEOPLE_TITLES[entry.type]} attribution={people.attribution}>
          <ul className="grid grid-cols-2 gap-x-4 gap-y-3 sm:grid-cols-3">
            {people.items.map((person, index) => (
              <li key={index} className="min-w-0 break-words">
                <span className="block font-semibold">{person.name}</span>
                <span className="text-[13px] text-muted-foreground">
                  {getRoleLabel(person.role)}
                </span>
              </li>
            ))}
          </ul>
        </DetailBlock>
      )}
    </div>
  )
}
