import type { UserProfileResponse } from '@/types'

export type ParticipationBlocker = 'suspended' | 'email' | 'username'

/** Qué le falta a una cuenta para escribir a otras personas. El mismo orden que usa la API. */
export function getParticipationBlocker(
  profile: UserProfileResponse
): ParticipationBlocker | null {
  if (profile.suspended) return 'suspended'
  if (!profile.email_verified) return 'email'
  if (!profile.username) return 'username'
  return null
}
