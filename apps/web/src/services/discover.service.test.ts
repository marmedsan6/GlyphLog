import { beforeEach, describe, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { getAnimeSeason, getDiscoverGames, getDiscoverManga } from './discover.service'

vi.mock('@/lib/api-client')

const mockGet = vi.mocked(apiClient.get)

describe('discover.service', () => {
  beforeEach(() => {
    mockGet.mockReset()
    mockGet.mockResolvedValue({ data: { items: [] } })
  })

  it('asks for the season of the given period', async () => {
    await getAnimeSeason('next')
    expect(mockGet).toHaveBeenCalledWith('/discover/anime-season', { params: { period: 'next' } })
  })

  it('asks for the manga list', async () => {
    await getDiscoverManga('new')
    expect(mockGet).toHaveBeenCalledWith('/discover/manga', { params: { list: 'new' } })
  })

  it('asks for the games of the window', async () => {
    await getDiscoverGames('quarter')
    expect(mockGet).toHaveBeenCalledWith('/discover/games', { params: { window: 'quarter' } })
  })
})
