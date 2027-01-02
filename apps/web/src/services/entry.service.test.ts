import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import {
  correctEntry,
  createEntry,
  updateEntry,
  updateEntryOnExit,
  uploadCoverImage,
} from './entry.service'
import { apiClient } from '@/lib/api-client'
import { clearAccessToken, setAccessToken } from '@/lib/auth-token'
import type { EntryResponse } from '@/types'

vi.mock('@/lib/api-client')
vi.mock('@/lib/env', () => ({ env: { apiUrl: 'http://api.test/api/v1' } }))

const mockPost = vi.mocked(apiClient.post)
const mockPut = vi.mocked(apiClient.put)

function makeEntry(overrides: Partial<EntryResponse> = {}): EntryResponse {
  return {
    id: 'entry-1',
    user_id: 'user-1',
    title: 'One Piece',
    type: 'anime',
    status: 'watching',
    rating: 9.5,
    year: 1999,
    notes: 'Notas',
    cover_image: null,
    genres: null,
    season: null,
    seasons: null,
    external_source: null,
    external_id: null,
    progress_unit: null,
    progress_total: null,
    current_progress: null,
    release_status: null,
    has_history: false,
    is_favorite: false,
    created_at: '2024-01-01T00:00:00Z',
    updated_at: '2024-01-02T00:00:00Z',
    ...overrides,
  }
}

describe('uploadCoverImage', () => {
  beforeEach(() => {
    mockPost.mockReset()
  })

  it('sends a multipart POST to /entries/{id}/cover', async () => {
    const file = new File(['image-bytes'], 'cover.png', { type: 'image/png' })
    const response = makeEntry({ cover_image: '/uploads/covers/new.png' })
    mockPost.mockResolvedValue({ data: response })

    const result = await uploadCoverImage('entry-1', file)

    expect(mockPost).toHaveBeenCalledWith('/entries/entry-1/cover', expect.any(FormData), {
      headers: { 'Content-Type': undefined },
    })
    expect(result).toEqual(response)
  })
})

describe('updateEntry', () => {
  it('envía solo los campos que cambian', async () => {
    mockPut.mockResolvedValue({ data: makeEntry() })

    await updateEntry('entry-1', { current_progress: 5, expected_updated_at: '2024-01-02' })

    expect(mockPut).toHaveBeenLastCalledWith('/entries/entry-1', {
      current_progress: 5,
      expected_updated_at: '2024-01-02',
    })
  })
})

describe('updateEntryOnExit', () => {
  const fetchMock = vi.fn(() => Promise.resolve(new Response()))

  beforeEach(() => {
    fetchMock.mockClear()
    vi.stubGlobal('fetch', fetchMock)
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    clearAccessToken()
  })

  it('envía con keepalive y el token de la sesión', () => {
    setAccessToken('token-de-prueba')

    updateEntryOnExit('entry-1', { notes: 'a medias' })

    expect(fetchMock).toHaveBeenCalledWith(
      'http://api.test/api/v1/entries/entry-1',
      expect.objectContaining({
        method: 'PUT',
        keepalive: true,
        body: JSON.stringify({ notes: 'a medias' }),
        headers: expect.objectContaining({ Authorization: 'Bearer token-de-prueba' }),
      })
    )
  })

  it('no envía nada sin sesión', () => {
    updateEntryOnExit('entry-1', { notes: 'a medias' })

    expect(fetchMock).not.toHaveBeenCalled()
  })
})

describe('correctEntry', () => {
  beforeEach(() => {
    mockPost.mockReset()
    mockPut.mockReset()
    mockPut.mockResolvedValue({ data: makeEntry() })
  })

  it('sube primero la portada nueva y guarda su ruta', async () => {
    const file = new File(['image-bytes'], 'cover.png', { type: 'image/png' })
    mockPost.mockResolvedValue({ data: makeEntry({ cover_image: '/uploads/covers/new.png' }) })

    await correctEntry('entry-1', { title: 'Otro', cover_image: file })

    expect(mockPost).toHaveBeenCalledWith('/entries/entry-1/cover', expect.any(FormData), {
      headers: { 'Content-Type': undefined },
    })
    expect(mockPut).toHaveBeenCalledWith('/entries/entry-1', {
      title: 'Otro',
      cover_image: '/uploads/covers/new.png',
    })
  })

  it('quita la portada con null', async () => {
    await correctEntry('entry-1', { cover_image: null })

    expect(mockPost).not.toHaveBeenCalled()
    expect(mockPut).toHaveBeenCalledWith('/entries/entry-1', { cover_image: null })
  })

  it('no toca la portada si no se ha cambiado', async () => {
    await correctEntry('entry-1', { season: null })

    expect(mockPut).toHaveBeenCalledWith('/entries/entry-1', { season: null })
  })
})

describe('createEntry', () => {
  beforeEach(() => {
    mockPost.mockReset()
    mockPost.mockResolvedValue({ data: makeEntry() })
  })

  function sentForm(): FormData {
    const [, form] = mockPost.mock.calls[0]
    return form as FormData
  }

  it('sends season and the external id in the multipart', async () => {
    await createEntry({
      title: 'Frieren',
      type: 'anime',
      status: 'plan_to_watch',
      season: 'fall',
      external_source: 'anilist',
      external_id: '154587',
    })

    const form = sentForm()
    expect(form.get('season')).toBe('fall')
    expect(form.get('external_source')).toBe('anilist')
    expect(form.get('external_id')).toBe('154587')
  })

  it('omits season and the external id when they are not set', async () => {
    await createEntry({ title: 'Berserk', type: 'manga', status: 'watching', season: null })

    const form = sentForm()
    expect(form.has('season')).toBe(false)
    expect(form.has('external_source')).toBe(false)
    expect(form.has('external_id')).toBe(false)
  })

  it('never sends half of the external id', async () => {
    await createEntry({
      title: 'Berserk',
      type: 'manga',
      status: 'watching',
      external_source: 'anilist',
      external_id: null,
    })

    const form = sentForm()
    expect(form.has('external_source')).toBe(false)
    expect(form.has('external_id')).toBe(false)
  })
})
