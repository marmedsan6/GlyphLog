import { apiClient } from '@/lib/api-client'
import { env } from '@/lib/env'
import type { components } from '@/types/api'

export type FeedbackKind = components['schemas']['FeedbackKind']
export type InboxItem = components['schemas']['InboxItem']
export type Inbox = components['schemas']['Inbox']
export type InboxReport = components['schemas']['InboxReport']
export type ForumInboxReport = components['schemas']['ForumInboxReport']
export type ForumReportAction = components['schemas']['ForumReportResolution']['action']
export type SuspendedAccount = components['schemas']['SuspendedAccount']
export type ReportAction = components['schemas']['ReportResolution']['action']

export interface FeedbackMessage {
  kind: FeedbackKind
  message: string
  contactAllowed: boolean
  /** Ruta en la que estaba la persona. Solo se envía con un fallo, igual que la captura. */
  page: string | null
  screenshot: File | null
}

export async function sendFeedback(feedback: FeedbackMessage): Promise<void> {
  const form = new FormData()
  form.append('kind', feedback.kind)
  form.append('message', feedback.message)
  form.append('contact_allowed', String(feedback.contactAllowed))
  // El navegador lo lee el servidor de la propia petición.
  if (feedback.kind === 'bug') {
    form.append('app_version', env.appVersion)
    if (feedback.page) form.append('page', feedback.page)
    if (feedback.screenshot) form.append('screenshot', feedback.screenshot)
  }
  await apiClient.post('/feedback', form, { headers: { 'Content-Type': undefined } })
}

export async function getInbox(): Promise<Inbox> {
  const response = await apiClient.get<Inbox>('/inbox')
  return response.data
}

/** Va con la sesión, así que no se puede poner su dirección en un `<img>`. */
export async function getInboxScreenshot(id: string): Promise<Blob> {
  const response = await apiClient.get<Blob>(`/inbox/${id}/screenshot`, { responseType: 'blob' })
  return response.data
}

export async function markInboxDone(id: string): Promise<void> {
  await apiClient.post(`/inbox/${id}/done`)
}

/** Resuelve lo que se ha leído: una denuncia que llegue después sigue en el buzón. */
export async function resolveReport(report: InboxReport, action: ReportAction): Promise<void> {
  await apiClient.post(`/inbox/reports/${report.id}/resolve`, {
    action,
    seen_until: report.created_at,
  })
}

export async function resolveForumReport(
  report: ForumInboxReport,
  action: ForumReportAction
): Promise<void> {
  await apiClient.post(`/inbox/forum-reports/${report.id}/resolve`, {
    action,
    seen_until: report.created_at,
  })
}

export async function liftSuspension(userId: string): Promise<void> {
  await apiClient.delete(`/inbox/suspended/${userId}`)
}
