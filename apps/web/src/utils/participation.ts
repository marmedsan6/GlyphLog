import type { UserProfileResponse } from '@/types'

export type ParticipationBlocker = 'suspended' | 'email' | 'username'

export const PARTICIPATION_MESSAGES: Record<ParticipationBlocker, string> = {
  suspended: 'Tu cuenta está suspendida',
  email: 'Confirma tu correo para participar',
  username: 'Elige un nombre de usuario para participar',
}

/** Qué le falta a una cuenta para escribir a otras personas. El mismo orden que usa la API. */
export function getParticipationBlocker(profile: UserProfileResponse): ParticipationBlocker | null {
  if (profile.suspended) return 'suspended'
  if (!profile.email_verified) return 'email'
  if (!profile.username) return 'username'
  return null
}
