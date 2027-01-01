import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type ListSummary = components['schemas']['ListSummary']
export type ListContents = components['schemas']['ListContents']
export type ListPage = components['schemas']['ListPage']
export type ListFilters = components['schemas']['ListFilters']
export type ListCreate = components['schemas']['ListCreate']
export type ListUpdate = components['schemas']['ListUpdate']
export type ListMembership = components['schemas']['ListMembership']

// Favoritas es una lista más para la API, con este id fijo.
export const FAVORITES_LIST_ID = 'favorites'

export async function getLists(): Promise<ListSummary[]> {
  const response = await apiClient.get<components['schemas']['ListCollection']>('/lists')
  return response.data.lists
}

export async function getList(id: string, page: number, limit: number): Promise<ListPage> {
  const response = await apiClient.get<ListPage>(`/lists/${id}`, { params: { page, limit } })
  return response.data
}

export async function createList(body: ListCreate): Promise<ListSummary> {
  const response = await apiClient.post<ListSummary>('/lists', body)
  return response.data
}

export async function updateList(id: string, body: ListUpdate): Promise<ListSummary> {
  const response = await apiClient.put<ListSummary>(`/lists/${id}`, body)
  return response.data
}

export async function deleteList(id: string): Promise<void> {
  await apiClient.delete(`/lists/${id}`)
}

// Lo que entraría ahora en una lista con esos filtros. axios no envía los que van a `null`.
export async function previewList(filters: ListFilters): Promise<ListContents> {
  const response = await apiClient.get<ListContents>('/lists/preview', { params: filters })
  return response.data
}

export async function getListGenres(): Promise<string[]> {
  const response = await apiClient.get<components['schemas']['ListGenres']>('/lists/genres')
  return response.data.genres
}

export async function getEntryLists(entryId: string): Promise<ListMembership[]> {
  const response = await apiClient.get<components['schemas']['EntryLists']>(
    `/entries/${entryId}/lists`
  )
  return response.data.lists
}

export async function setListMember(
  listId: string,
  entryId: string,
  included: boolean
): Promise<void> {
  const path = `/lists/${listId}/entries/${entryId}`
  if (included) await apiClient.put(path)
  else await apiClient.delete(path)
}
