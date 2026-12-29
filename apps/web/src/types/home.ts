import type { components } from '@/types/api'

export type ContinuingItem = components['schemas']['ContinuingItem']
export type WeekPace = components['schemas']['WeekPace']
export type LibraryTitles = components['schemas']['LibraryTitles']
export type LibraryExternalIds = components['schemas']['LibraryExternalIds']
export type HomeMeResponse = components['schemas']['HomeMeResponse']
export type RatedEntryReason = Extract<ForYouReason, { kind: 'rated_entry' }>
export type FavoriteGenresReason = Extract<ForYouReason, { kind: 'favorite_genres' }>
export type ForYouReason = components['schemas']['ForYouReason']
export type ForYouItem = components['schemas']['ForYouItem']
export type ForYouResponse = components['schemas']['ForYouResponse']
