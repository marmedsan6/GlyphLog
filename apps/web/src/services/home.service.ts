import { apiClient } from '@/lib/api-client'
import type { ForYouResponse, HomeMeResponse } from '@/types/home'

// Capa personal de la portada: necesitan sesión (el interceptor añade el token).

export async function getHomeMe(): Promise<HomeMeResponse> {
  const response = await apiClient.get<HomeMeResponse>('/home/me')
  return response.data
}

export async function getHomeForYou(): Promise<ForYouResponse> {
  const response = await apiClient.get<ForYouResponse>('/home/for-you')
  return response.data
}
