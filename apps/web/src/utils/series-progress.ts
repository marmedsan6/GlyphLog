import type { EntryResponse } from '@/types'

type Seasons = EntryResponse['seasons'] | undefined

export function airedCount(seasons: Seasons) {
  return seasons?.length ? seasons.reduce((sum, season) => sum + season.aired, 0) : null
}

// En la frontera entre temporadas solo saltamos si ya hay algo que ver.
export function seasonPosition(progress: number, seasons: Seasons) {
  let offset = 0
  for (const [index, season] of (seasons ?? []).entries()) {
    const end = offset + season.episodes
    const next = seasons?.[index + 1]
    if (progress > end && !next) return null
    if (progress < end || !next || (progress === end && !next.aired)) {
      return { season: season.number, episode: progress - offset, total: season.episodes }
    }
    offset = end
  }
  return null
}

export function formatSeriesProgress(progress: number, seasons: Seasons) {
  const pos = seasonPosition(progress, seasons)
  if (!pos?.total) return `ep. ${progress}`
  return `T${pos.season}, ep. ${pos.episode} de ${pos.total}`
}

// Un episodio concreto pertenece a su temporada aunque sea el último.
export function episodeLabel(number: number, seasons: Seasons) {
  let local = number
  for (const season of seasons ?? []) {
    if (local <= season.episodes || !season.episodes) return `T${season.number}, ep. ${local}`
    local -= season.episodes
  }
  return `Episodio ${number}`
}
