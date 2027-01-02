import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'
import type { ReportReason } from './community.service'

type Schemas = components['schemas']

export type ForumSection = Schemas['ForumSection']
export type ForumOverview = Schemas['ForumOverview']
export type ForumTalkedWork = Schemas['ForumTalkedWork']
export type ForumPage = Schemas['ForumPage']
export type ForumPostSummary = Schemas['ForumPostSummary']
export type ForumPost = Schemas['ForumPost']
export type ForumPostWrite = Schemas['ForumPostWrite']
export type ForumWork = Schemas['ForumWork']
export type ForumReply = Schemas['ForumReply']
export type ForumReplyPage = Schemas['ForumReplyPage']
export type ForumSort = 'popular' | 'recent'

export interface ForumFilters {
  section: ForumSection | null
  mine: boolean
  sort: ForumSort
}

export async function getForumOverview(): Promise<ForumOverview> {
  const response = await apiClient.get<ForumOverview>('/forum/overview')
  return response.data
}

export async function getForumPosts(
  { section, mine, sort }: ForumFilters,
  page: number,
  limit: number
): Promise<ForumPage> {
  const response = await apiClient.get<ForumPage>('/forum/posts', {
    params: { section: section ?? undefined, mine: mine || undefined, sort, page, limit },
  })
  return response.data
}

// El id puede venir de la dirección de la página, no solo de la API.
const postPath = (id: string) => `/forum/posts/${encodeURIComponent(id)}`

export async function getForumPost(id: string): Promise<ForumPost> {
  const response = await apiClient.get<ForumPost>(postPath(id))
  return response.data
}

export async function createForumPost(body: ForumPostWrite): Promise<ForumPost> {
  const response = await apiClient.post<ForumPost>('/forum/posts', body)
  return response.data
}

export async function updateForumPost(id: string, body: ForumPostWrite): Promise<ForumPost> {
  const response = await apiClient.put<ForumPost>(postPath(id), body)
  return response.data
}

export async function deleteForumPost(id: string): Promise<void> {
  await apiClient.delete(postPath(id))
}

export async function setForumVote(id: string, voted: boolean): Promise<void> {
  const path = `${postPath(id)}/vote`
  await (voted ? apiClient.put(path) : apiClient.delete(path))
}

export async function reportForumPost(id: string, reason: ReportReason): Promise<void> {
  await apiClient.post(`${postPath(id)}/report`, { reason })
}

export async function getForumReplies(
  postId: string,
  page: number,
  limit: number
): Promise<ForumReplyPage> {
  const response = await apiClient.get<ForumReplyPage>(`${postPath(postId)}/replies`, {
    params: { page, limit },
  })
  return response.data
}

export async function createForumReply(postId: string, text: string): Promise<ForumReply> {
  const response = await apiClient.post<ForumReply>(`${postPath(postId)}/replies`, { text })
  return response.data
}

export async function updateForumReply(id: string, text: string): Promise<ForumReply> {
  const response = await apiClient.put<ForumReply>(`/forum/replies/${id}`, { text })
  return response.data
}

export async function deleteForumReply(id: string): Promise<void> {
  await apiClient.delete(`/forum/replies/${id}`)
}

export async function reportForumReply(id: string, reason: ReportReason): Promise<void> {
  await apiClient.post(`/forum/replies/${id}/report`, { reason })
}
