import type { ReportReason } from '@/services/community.service'

export const REPORT_REASONS: Record<ReportReason, string> = {
  insults: 'Insultos o acoso',
  spoiler: 'Destripa la historia sin avisar',
  spam: 'Publicidad o spam',
  other: 'Otra cosa',
}

export const REPORT_REASON_ORDER: ReportReason[] = ['insults', 'spoiler', 'spam', 'other']
