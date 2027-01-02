import { Link } from 'react-router-dom'
import { ProfileAvatar } from '@/components/shared/profile-avatar'
import { cn } from '@/lib/utils'
import type { Person } from '@/services/community.service'

export function PersonAvatar({ person, className }: { person: Person; className?: string }) {
  return (
    // El nombre ya está escrito al lado.
    <span aria-hidden="true" className="shrink-0">
      <ProfileAvatar
        avatarUrl={person.avatar_url}
        displayName={person.username}
        className={className}
      />
    </span>
  )
}

export function PersonName({ person, className }: { person: Person; className?: string }) {
  return (
    <Link
      to={`/users/${encodeURIComponent(person.username)}`}
      className={cn(
        'rounded-[2px] text-sm font-semibold text-foreground underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
        className
      )}
    >
      {person.username}
    </Link>
  )
}
