import { ArrowBigUp } from 'lucide-react'
import { useForumVote } from '@/hooks/useForum'
import { useProfile } from '@/hooks/useProfile'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import type { ForumPost, ForumPostSummary } from '@/services/forum.service'
import { getParticipationBlocker, PARTICIPATION_MESSAGES } from '@/utils/participation'

interface VoteButtonProps {
  post: Pick<ForumPost | ForumPostSummary, 'id' | 'title' | 'own' | 'votes' | 'voted'>
}

export function VoteButton({ post }: VoteButtonProps) {
  const { data: profile } = useProfile()
  const vote = useForumVote(post.id)
  const count = post.votes === 1 ? '1 voto' : `${post.votes} votos`

  function handleClick(): void {
    const blocker = profile && getParticipationBlocker(profile)
    if (blocker) {
      toast({ title: PARTICIPATION_MESSAGES[blocker] })
      return
    }
    vote.mutate(!post.voted)
  }

  return (
    <button
      type="button"
      // Lo propio no se vota: el número se queda como dato.
      disabled={post.own || vote.isPending}
      aria-pressed={post.own ? undefined : post.voted}
      aria-label={post.own ? count : `Votar: ${post.title}. ${count}`}
      onClick={handleClick}
      className={cn(
        'relative z-10 inline-flex min-h-11 items-center gap-1.5 rounded-[3px] border px-3 text-[13px] font-semibold tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring lg:min-h-9',
        post.voted
          ? 'border-primary bg-primary text-primary-foreground'
          : 'border-border text-muted-foreground enabled:hover:border-foreground/40',
        post.own && 'opacity-70'
      )}
    >
      <ArrowBigUp aria-hidden="true" className="h-4 w-4" />
      {post.votes}
    </button>
  )
}
