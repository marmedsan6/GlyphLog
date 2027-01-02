import { apiClient } from '@/lib/api-client'
import type {
  AnimeSeasonResponse,
  GameWindow,
  GamesResponse,
  MangaList,
  MangaResponse,
  ReleasesResponse,
  ReleaseType,
  SeasonPeriod,
} from '@/types/discover'

// Endpoints públicos de la portada: no necesitan sesión y el servidor los cachea.

export async function getAnimeSeason(period: SeasonPeriod): Promise<AnimeSeasonResponse> {
  const response = await apiClient.get<AnimeSeasonResponse>('/discover/anime-season', {
    params: { period },
  })
  return response.data
}

export async function getDiscoverManga(list: MangaList): Promise<MangaResponse> {
  const response = await apiClient.get<MangaResponse>('/discover/manga', { params: { list } })
  return response.data
}

export async function getDiscoverGames(window: GameWindow): Promise<GamesResponse> {
  const response = await apiClient.get<GamesResponse>('/discover/games', { params: { window } })
  return response.data
}

export async function getReleases(
  type: ReleaseType,
  period: SeasonPeriod
): Promise<ReleasesResponse> {
  const response = await apiClient.get<ReleasesResponse>('/discover/releases', {
    params: { type, period },
  })
  return response.data
}
