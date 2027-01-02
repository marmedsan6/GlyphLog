import { isAxiosError } from 'axios'
import { apiClient } from '@/lib/api-client'
import type { components } from '@/types/api'

export type WebSession = components['schemas']['SessionResponse']
type SessionListResponse = components['schemas']['SessionListResponse']
type MailRequest = components['schemas']['MailRequest']
type LinkRecovery = components['schemas']['LinkPassword']
type PasswordChange = components['schemas']['PasswordChange']
type AccountDeletion = components['schemas']['AccountDeletion']

/** Pide el enlace. La respuesta es la misma exista o no la cuenta. */
export async function requestRecoveryLink(data: MailRequest): Promise<void> {
  await apiClient.post('/auth/recover/request', data)
}

/** Cambia la contraseña con el enlace del correo. */
export async function recoverWithLink(data: LinkRecovery): Promise<void> {
  await apiClient.post('/auth/recover/link', data)
}

/** Envía el enlace para confirmar el correo de la cuenta abierta. */
export async function requestEmailConfirmation(): Promise<void> {
  await apiClient.post('/users/me/email/confirmation')
}

export async function confirmEmail(token: string): Promise<void> {
  await apiClient.post('/auth/email/confirm', { token })
}

export async function changePassword(data: PasswordChange): Promise<void> {
  await apiClient.put('/users/me/password', data)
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
