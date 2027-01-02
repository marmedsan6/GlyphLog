import { Link } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { Plus } from 'lucide-react'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { TypeTag } from '@/components/shared/library/type-tag'
import { Button } from '@/components/ui/button'
import { useCreateEntry } from '@/hooks/useCreateEntry'
import { FORUM_QUERY_KEY } from '@/hooks/useForum'
import { toast } from '@/hooks/use-toast'
import type { ForumWork } from '@/services/forum.service'
import { getSaveErrorMessage, isConflictError } from '@/utils/api-errors'
import { forumWorkToEntry } from '@/utils/discover-entry'

const CARD =
  'flex flex-wrap items-center gap-3 rounded-[4px] border border-border bg-background p-2'

/** La obra de la que se habla: abre tu ficha si la tienes y, si no, deja añadirla. */
export function LinkedWork({ work }: { work: ForumWork }) {
  const queryClient = useQueryClient()
  const refresh = () => void queryClient.invalidateQueries({ queryKey: [FORUM_QUERY_KEY] })
  const add = useCreateEntry({
    onSuccess: () => {
      toast({ title: `${work.title} está en tus pendientes` })
      refresh()
    },
    onError: (error) => {
      if (isConflictError(error)) {
        toast({ title: 'Ya estaba en tu colección' })
        refresh()
        return
      }
      toast({
        variant: 'destructive',
        title: 'No se ha podido añadir',
        description: getSaveErrorMessage(error),
      })
    },
  })

  const info = (
    <>
      <EntryCover coverImage={work.cover_image} className="w-11" />
      <span className="min-w-[8.5rem] flex-1">
        <span className="block break-words text-sm font-semibold">{work.title}</span>
        <TypeTag type={work.type} />
      </span>
    </>
  )

  if (work.entry_id) {
    return (
      <Link
        to={`/entries/${work.entry_id}`}
        className={`${CARD} hover:border-foreground/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring`}
      >
        {info}
        <span className="pr-2 text-[13px] text-muted-foreground">En tu colección</span>
      </Link>
    )
  }
  return (
    <div className={CARD}>
      {info}
      <Button
        type="button"
        variant="outline"
        className="h-11"
        disabled={add.isPending || add.isSuccess}
        onClick={() => add.mutate(forumWorkToEntry(work))}
      >
        <Plus aria-hidden="true" />
        Añadir a pendientes
      </Button>
    </div>
  )
}
