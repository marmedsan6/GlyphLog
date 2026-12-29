import { apiClient } from '@/lib/api-client'
import { getAccessToken } from '@/lib/auth-token'
import { trackExitSave } from '@/lib/exit-saves'
import { env } from '@/lib/env'
import type {
  EntryCorrection,
  EntryCreate,
  EntryDetails,
  EntryResponse,
  EntryUpdateBody,
  PaginatedEntryResponse,
  EntryType,
} from '@/types'
import type { components, paths } from '@/types/api'

export type GetEntriesParams = NonNullable<paths['/api/v1/entries/']['get']['parameters']['query']>

export async function getEntries(params?: GetEntriesParams): Promise<PaginatedEntryResponse> {
  const response = await apiClient.get<PaginatedEntryResponse>('/entries/', {
    params,
  })
  return response.data
}

export async function getEntry(id: string): Promise<EntryResponse> {
  const response = await apiClient.get<EntryResponse>(`/entries/${id}`)
  return response.data
}

export async function getEntryDetails(id: string): Promise<EntryDetails> {
  const response = await apiClient.get<EntryDetails>(`/entries/${id}/details`)
  return response.data
}

export async function linkEntry(id: string, externalId: string): Promise<EntryResponse> {
  const body: components['schemas']['CatalogLink'] = { external_id: externalId }
  const response = await apiClient.put<EntryResponse>(`/entries/${id}/catalog-link`, body)
  return response.data
}

export async function uploadCoverImage(id: string, file: File): Promise<EntryResponse> {
  const formData = new FormData()
  formData.append('cover_image', file)

  const response = await apiClient.post<EntryResponse>(`/entries/${id}/cover`, formData, {
    headers: { 'Content-Type': undefined },
  })
  return response.data
}

// PUT parcial: solo cambian los campos que van en el cuerpo.
export async function updateEntry(id: string, body: EntryUpdateBody): Promise<EntryResponse> {
  const response = await apiClient.put<EntryResponse>(`/entries/${id}`, body)
  return response.data
}

// Al cerrar la página, axios cancela sus peticiones. `fetch` con `keepalive` es la única
// forma de que lo pendiente llegue, así que esta es la excepción a usar `apiClient`.
export function updateEntryOnExit(id: string, body: EntryUpdateBody): void {
  const token = getAccessToken()
  if (!token) return
  const save = fetch(`${env.apiUrl}/entries/${id}`, {
    method: 'PUT',
    keepalive: true,
    headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
    body: JSON.stringify(body),
  })
  trackExitSave(save)
}

export async function correctEntry(id: string, data: EntryCorrection): Promise<EntryResponse> {
  const { cover_image, ...body } = data
  let coverPath: string | null | undefined = cover_image === null ? null : undefined
  if (cover_image instanceof File) {
    coverPath = (await uploadCoverImage(id, cover_image)).cover_image
  }
  return updateEntry(id, coverPath === undefined ? body : { ...body, cover_image: coverPath })
}

export async function deleteEntry(id: string): Promise<void> {
  await apiClient.delete(`/entries/${id}`)
}

export interface ResetProgressData {
  reason?: string | null
  new_type?: EntryType | null
  new_progress_total?: number | null
}

export async function resetProgress(id: string, data: ResetProgressData): Promise<EntryResponse> {
  const body: components['schemas']['ProgressResetRequest'] = {
    reason: data.reason?.trim() || null,
    new_type: data.new_type ?? null,
    new_progress_total: data.new_progress_total ?? null,
  }

  const response = await apiClient.post<EntryResponse>(`/entries/${id}/progress/reset`, body)
  return response.data
}

export type ProgressHistoryEvent = components['schemas']['ProgressEventResponse']
export type PaginatedProgressHistory = components['schemas']['PaginatedProgressHistoryResponse']

export async function getProgressHistory(
  id: string,
  cursor?: string | null
): Promise<PaginatedProgressHistory> {
  const response = await apiClient.get<PaginatedProgressHistory>(
    `/entries/${id}/progress/history`,
    {
      params: cursor ? { cursor } : undefined,
    }
  )
  return response.data
}

export async function createEntry(data: EntryCreate): Promise<EntryResponse> {
  const formData = new FormData()
  formData.append('title', data.title)
  formData.append('type', data.type)
  formData.append('status', data.status)

  if (data.rating != null) {
    formData.append('rating', String(data.rating))
  }
  if (data.year != null) {
    formData.append('year', String(data.year))
  }
  if (data.notes != null && data.notes !== '') {
    formData.append('notes', data.notes)
  }
  if (data.progress_unit != null) {
    formData.append('progress_unit', data.progress_unit)
  }
  if (data.progress_total != null) {
    formData.append('progress_total', String(data.progress_total))
  }
  if (data.season != null) {
    formData.append('season', data.season)
  }
  // La API exige el origen y el id juntos.
  if (data.external_source != null && data.external_id != null) {
    formData.append('external_source', data.external_source)
    formData.append('external_id', data.external_id)
  }

  if (data.cover_image != null) {
    if (data.cover_image instanceof File) {
      formData.append('cover_image', data.cover_image)
    } else if (typeof data.cover_image === 'string') {
      formData.append('cover_image_url', data.cover_image)
    }
  }

  // FormData necesita que NO se envíe Content-Type header,
  // para que el browser lo configure automáticamente con el boundary correcto.
  const response = await apiClient.post<EntryResponse>('/entries', formData, {
    headers: { 'Content-Type': undefined },
  })
  return response.data
}
