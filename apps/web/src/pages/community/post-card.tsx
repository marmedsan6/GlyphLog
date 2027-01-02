import { Link } from 'react-router-dom'
import { MessageSquare } from 'lucide-react'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { ProfileAvatar } from '@/components/shared/profile-avatar'
import { Skeleton } from '@/components/shared/skeleton'
import { cn } from '@/lib/utils'
import type { ForumPostSummary } from '@/services/forum.service'
import { relativeDate } from '@/utils/relative-date'
import { SectionName } from './section-mark'
import { VoteButton } from './vote-button'

/** Toda la tarjeta lleva a la publicación; el voto queda por encima del enlace. */
export function PostCard({ post }: { post: ForumPostSummary }) {
  const replies = post.replies === 1 ? '1 respuesta' : `${post.replies} respuestas`
  return (
    <li className="relative flex overflow-hidden rounded-[4px] border border-border bg-card hover:border-foreground/40">
      {post.work && (
        <EntryCover
          coverImage={post.work.cover_image}
          alt={post.work.title}
          className="m-3.5 mr-0 w-[68px] self-start sm:m-0 sm:aspect-auto sm:w-[132px] sm:self-stretch sm:rounded-none"
        />
      )}
      <div className="min-w-0 flex-1 p-3.5 sm:p-4">
        <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
          <span aria-hidden="true" className={cn('shrink-0', post.work && 'hidden sm:block')}>
            <ProfileAvatar
              avatarUrl={post.author.avatar_url}
              displayName={post.author.username}
              className="h-6 w-6"
            />
          </span>
          <p className="min-w-0 break-words">
            <span className="font-semibold text-foreground">{post.author.username}</span> en{' '}
            <SectionName section={post.section} />,{' '}
            <span className="whitespace-nowrap">{relativeDate(post.created_at)}</span>
          </p>
        </div>
        <h2 className="mt-2 break-words font-display text-lg font-extrabold leading-tight sm:text-xl">
          <Link
            to={`/community/${post.id}`}
            className="after:absolute after:inset-0 focus-visible:outline-none focus-visible:after:rounded-[4px] focus-visible:after:ring-2 focus-visible:after:ring-inset focus-visible:after:ring-ring"
          >
            {post.title}
          </Link>
        </h2>
        {post.excerpt && (
          <p className="mt-1.5 line-clamp-2 break-words text-sm leading-relaxed text-muted-foreground">
            {post.excerpt}
          </p>
        )}
        <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[13px] text-muted-foreground">
          <VoteButton post={post} />
          <span className="inline-flex items-center gap-1.5 font-semibold tabular-nums">
            <MessageSquare aria-hidden="true" className="h-4 w-4" />
            <span aria-hidden="true">{post.replies}</span>
            <span className="sr-only">{replies}</span>
          </span>
          {post.last_reply && (
            <span className="hidden min-w-0 truncate sm:block">
              {post.last_reply.username} respondió {relativeDate(post.last_reply.created_at)}
            </span>
          )}
        </div>
      </div>
    </li>
  )
}

export function PostCardSkeleton() {
  return (
    <div className="flex overflow-hidden rounded-[4px] border border-border bg-card">
      <Skeleton className="m-3.5 mr-0 aspect-[2/3] w-[68px] shrink-0 self-start sm:m-0 sm:aspect-auto sm:w-[132px] sm:self-stretch sm:rounded-none" />
      <div className="min-w-0 flex-1 p-3.5 sm:p-4">
        <Skeleton className="h-6 w-1/2" />
        <Skeleton className="mt-2 h-[22px] w-4/5 sm:h-[25px]" />
        <Skeleton className="mt-1.5 h-[45px] w-full" />
        <Skeleton className="mt-3 h-11 w-16 lg:h-9" />
      </div>
    </div>
  )
}
