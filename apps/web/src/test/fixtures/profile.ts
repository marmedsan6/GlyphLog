import type { UserProfileResponse } from '@/types'

export function makeProfile(overrides: Partial<UserProfileResponse> = {}): UserProfileResponse {
  return {
    id: 'user-1',
    email: 'test@example.com',
    username: 'gamer',
    avatar_url: 'https://api.dicebear.com/9.x/pixel-art/svg?seed=user-1',
    bio: null,
    email_verified: false,
    google_linked: false,
    has_password: true,
    hidden_types: [],
    is_admin: false,
    activity_visibility: 'friends',
    suspended: false,
    ...overrides,
  }
}
