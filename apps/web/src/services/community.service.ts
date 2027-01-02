import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

type Schemas = components['schemas']

export type Comment = Schemas['Comment']
export type CommentPage = Schemas['CommentPage']
export type CommentBlocker = Schemas['CommentBlocker']
export type CommentWrite = Schemas['CommentWrite']
export type ReportReason = Schemas['CommentReport']['reason']
export type Person = Schemas['Person']
export type FriendsOverview = Schemas['FriendsOverview']
export type FriendRequestResult = Schemas['FriendRequestResult']
export type PublicProfile = Schemas['PublicProfile']
export type PublicWork = Schemas['PublicWork']
export type ActivityVisibility = PublicProfile['activity_visibility']

export async function getComments(
  entryId: string,
  page: number,
  limit: number
): Promise<CommentPage> {
  const response = await apiClient.get<CommentPage>(`/entries/${entryId}/comments`, {
    params: { page, limit },
  })
  return response.data
}

export async function saveComment(entryId: string, body: CommentWrite): Promise<Comment> {
  const response = await apiClient.put<Comment>(`/entries/${entryId}/comment`, body)
  return response.data
}

export async function deleteComment(entryId: string): Promise<void> {
  await apiClient.delete(`/entries/${entryId}/comment`)
}

export async function reportComment(commentId: string, reason: ReportReason): Promise<void> {
  await apiClient.post(`/comments/${commentId}/report`, { reason })
}

export async function getFriends(): Promise<FriendsOverview> {
  const response = await apiClient.get<FriendsOverview>('/friends')
  return response.data
}

export async function requestFriend(username: string): Promise<FriendRequestResult> {
  const response = await apiClient.post<FriendRequestResult>('/friends/requests', { username })
  return response.data
}

// El nombre puede venir de la dirección de la página, no solo de la API.
const pathOf = (base: string, username: string) => `${base}/${encodeURIComponent(username)}`

export async function acceptFriend(username: string): Promise<void> {
  await apiClient.put(pathOf('/friends', username))
}

/** Quita a un amigo, rechaza su solicitud o cancela la tuya. */
export async function removeFriend(username: string): Promise<void> {
  await apiClient.delete(pathOf('/friends', username))
}

export async function blockPerson(username: string): Promise<void> {
  await apiClient.put(pathOf('/blocks', username))
}

export async function unblockPerson(username: string): Promise<void> {
  await apiClient.delete(pathOf('/blocks', username))
}

export async function getPublicProfile(username: string): Promise<PublicProfile> {
  const response = await apiClient.get<PublicProfile>(pathOf('/users', username))
  return response.data
}
