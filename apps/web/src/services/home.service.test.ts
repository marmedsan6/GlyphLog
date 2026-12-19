import { beforeEach, describe, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { makeForYou, makeHomeMe } from '@/test/fixtures/home'
import { getHomeForYou, getHomeMe } from './home.service'

vi.mock('@/lib/api-client')

const mockGet = vi.mocked(apiClient.get)

describe('home.service', () => {
  beforeEach(() => {
    mockGet.mockReset()
  })

  it('asks for the personal layer of the homepage', async () => {
    const me = makeHomeMe()
    mockGet.mockResolvedValue({ data: me })

    await expect(getHomeMe()).resolves.toEqual(me)
    expect(mockGet).toHaveBeenCalledWith('/home/me')
  })

  it('asks for the recommendations', async () => {
    const forYou = makeForYou()
    mockGet.mockResolvedValue({ data: forYou })

    await expect(getHomeForYou()).resolves.toEqual(forYou)
    expect(mockGet).toHaveBeenCalledWith('/home/for-you')
  })
})
