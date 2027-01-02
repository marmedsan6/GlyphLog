import { isAxiosError } from 'axios'
import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type WebSession = components['schemas']['SessionResponse']
type SessionListResponse = components['schemas']['SessionListResponse']
type RecoveryCodeResponse = components['schemas']['RecoveryCodeResponse']
type RecoverRequest = components['schemas']['RecoverRequest']
type MailRequest = components['schemas']['MailRequest']
type LinkRecovery = components['schemas']['LinkPassword']
type PasswordChange = components['schemas']['PasswordChange']
type PasswordConfirmation = components['schemas']['PasswordConfirmation']
type AccountDeletion = components['schemas']['AccountDeletion']

/** Cambia la contraseña con el código y devuelve el que lo sustituye. */
export async function recoverAccount(data: RecoverRequest): Promise<string> {
  const response = await apiClient.post<RecoveryCodeResponse>('/auth/recover', data)
  return response.data.recovery_code
}

/** Pide el enlace. La respuesta es la misma exista o no la cuenta. */
export async function requestRecoveryLink(data: MailRequest): Promise<void> {
  await apiClient.post('/auth/recover/request', data)
}

/** Cambia la contraseña con el enlace del correo y devuelve el código que sustituye al anterior. */
export async function recoverWithLink(data: LinkRecovery): Promise<string> {
  const response = await apiClient.post<RecoveryCodeResponse>('/auth/recover/link', data)
  return response.data.recovery_code
}

/** Envía el enlace para confirmar el correo de la cuenta abierta. */
export async function requestEmailConfirmation(): Promise<void> {
  await apiClient.post('/users/me/email/confirmation')
}

export async function confirmEmail(token: string): Promise<void> {
  await apiClient.post('/auth/email/confirm', { token })
}

/** Cambia la contraseña y devuelve otro código: el que hubiera deja de valer. */
export async function changePassword(data: PasswordChange): Promise<string> {
  const response = await apiClient.put<RecoveryCodeResponse>('/users/me/password', data)
  return response.data.recovery_code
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

const EXPORT_END = '"complete":true}'

export async function exportAccount(): Promise<Blob> {
  try {
    const response = await apiClient.get<Blob>('/users/me/export', { responseType: 'blob' })
    // La API lo escribe sobre la marcha y esto es lo último: sin ello se ha cortado a medias.
    if (!(await response.data.slice(-EXPORT_END.length).text()).endsWith(EXPORT_END)) {
      throw new Error('La descarga ha llegado incompleta. Vuelve a intentarlo.')
    }
    return response.data
  } catch (error) {
    // Al pedir un archivo, el cuerpo de un error también llega como Blob y esconde el motivo.
    if (isAxiosError(error) && error.response?.data instanceof Blob) {
      const text = await error.response.data.text()
      error.response.data = parseErrorBody(text)
    }
    throw error
  }
}

function parseErrorBody(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return {}
  }
}

export async function deleteAccount(confirmation: string): Promise<void> {
  const body: AccountDeletion = { confirmation }
  await apiClient.delete('/users/me', { data: body })
}
