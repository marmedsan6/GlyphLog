import { Link } from 'react-router-dom'
import { ProfileAvatar } from '@/components/shared/profile-avatar'
import type { Person } from '@/services/community.service'

interface PersonLinkProps {
  person: Person
  detail?: string | null
}

export function PersonLink({ person, detail }: PersonLinkProps) {
  return (
    <Link
      to={`/users/${encodeURIComponent(person.username)}`}
      className="flex min-h-11 min-w-0 items-center gap-3 rounded-[3px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      {/* El nombre ya está escrito al lado. */}
      <span aria-hidden="true">
        <ProfileAvatar avatarUrl={person.avatar_url} displayName={person.username} size="sm" />
      </span>
      <span className="min-w-0">
        <span className="block truncate text-sm font-semibold">{person.username}</span>
        {detail && (
          <span className="block truncate text-[13px] text-muted-foreground">{detail}</span>
        )}
      </span>
    </Link>
  )
}
