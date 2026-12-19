import type { AnimeSeason } from '@/types'

export const SEASON_LABELS: Record<AnimeSeason, string> = {
  winter: 'Invierno',
  spring: 'Primavera',
  summer: 'Verano',
  fall: 'Otoño',
}

export const SEASON_OPTIONS: { value: AnimeSeason; label: string }[] = (
  ['winter', 'spring', 'summer', 'fall'] as const
).map((value) => ({ value, label: SEASON_LABELS[value] }))

// «Otoño 2026», o solo «Otoño» si la entrada no tiene año.
export function getSeasonLabel(season: AnimeSeason, year?: number | null): string {
  const label = SEASON_LABELS[season]
  return year != null ? `${label} ${year}` : label
}
