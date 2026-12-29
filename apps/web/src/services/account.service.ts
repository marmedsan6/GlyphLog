import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type WebSession = components['schemas']['SessionResponse']
type SessionListResponse = components['schemas']['SessionListResponse']
type RecoveryCodeResponse = components['schemas']['RecoveryCodeResponse']
type RecoverRequest = components['schemas']['RecoverRequest']
type PasswordChange = components['schemas']['PasswordChange']
type PasswordConfirmation = components['schemas']['PasswordConfirmation']
type AccountDeletion = components['schemas']['AccountDeletion']

/** Cambia la contraseña con el código y devuelve el que lo sustituye. */
export async function recoverAccount(data: RecoverRequest): Promise<string> {
  const response = await apiClient.post<RecoveryCodeResponse>('/auth/recover', data)
  return response.data.recovery_code
}

export async function changePassword(data: PasswordChange): Promise<void> {
  await apiClient.put('/users/me/password', data)
}

/** Genera otro código de recuperación. Solo se devuelve esta vez. */
export async function renewRecoveryCode(currentPassword: string): Promise<string> {
  const body: PasswordConfirmation = { current_password: currentPassword }
  const response = await apiClient.post<RecoveryCodeResponse>('/users/me/recovery-code', body)
  return response.data.recovery_code
}

export async function listSessions(): Promise<WebSession[]> {
  const response = await apiClient.get<SessionListResponse>('/auth/sessions')
  return response.data.sessions
}

export async function revokeSession(id: string): Promise<void> {
  await apiClient.delete(`/auth/sessions/${id}`)
}

export async function exportAccount(): Promise<Blob> {
  const response = await apiClient.get<Blob>('/users/me/export', { responseType: 'blob' })
  return response.data
}

export async function deleteAccount(confirmation: string): Promise<void> {
  const body: AccountDeletion = { confirmation }
  await apiClient.delete('/users/me', { data: body })
}
