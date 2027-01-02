import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { TypeTag } from '@/components/shared/library/type-tag'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useDebounce } from '@/hooks/useDebounce'
import { toast } from '@/hooks/use-toast'
import { useSearchEntries } from '@/hooks/useSearchEntries'
import { getEntry } from '@/services/entry.service'
import type { EntryType } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'

export interface PickedWork {
  title: string
  type: EntryType
  cover_image: string | null
}

interface WorkPickerProps {
  work: PickedWork | null
  onPick: (entryId: string, work: PickedWork) => void
  onRemove: () => void
}

/** Enlaza una obra de la propia colección. */
export function WorkPicker({ work, onPick, onRemove }: WorkPickerProps) {
  const [search, setSearch] = useState('')
  const query = useDebounce(search.trim())
  const { entries, isLoading, isError } = useSearchEntries(query)
  // La lista no dice si una entrada está vinculada al catálogo: se mira al elegirla.
  const pick = useMutation({
    mutationFn: getEntry,
    onSuccess: (entry) => {
      if (!entry.external_id) {
        toast({
          title: 'Esa obra no está vinculada al catálogo',
          description: 'Vincúlala desde su ficha para poder enlazarla.',
        })
        return
      }
      setSearch('')
      onPick(entry.id, entry)
    },
    onError: (error) =>
      toast({
        variant: 'destructive',
        title: 'No se ha podido enlazar',
        description: getSaveErrorMessage(error),
      }),
  })

  if (work) {
    return (
      <div role="group" aria-labelledby="post-work">
        <p id="post-work" className="mb-1.5 text-sm font-medium">
          Obra (opcional)
        </p>
        <div className="flex items-center gap-3 rounded-[4px] border border-border bg-card p-2">
          <EntryCover coverImage={work.cover_image} className="w-11" />
          <span className="min-w-0 flex-1">
            <span className="block break-words text-sm font-semibold">{work.title}</span>
            <TypeTag type={work.type} />
          </span>
          <Button
            type="button"
            variant="outline"
            className="h-11"
            aria-label={`Quitar ${work.title}`}
            onClick={onRemove}
          >
            Quitar
          </Button>
        </div>
      </div>
    )
  }

  // Con lo escrito a medias todavía no se sabe si está o no.
  const isSettled = query.length >= 2 && query === search.trim() && !isLoading && !isError
  return (
    <div>
      <label htmlFor="post-work-search" className="mb-1.5 block text-sm font-medium">
        Obra (opcional)
      </label>
      <Input
        id="post-work-search"
        value={search}
        onChange={(event) => setSearch(event.target.value)}
        // Intro publicaría a medias.
        onKeyDown={(event) => {
          if (event.key === 'Enter') event.preventDefault()
        }}
        autoComplete="off"
        placeholder="Busca en tu colección"
        className="h-11"
      />
      {query.length >= 2 && entries.length > 0 && (
        <ul
          aria-label="Obras de tu colección"
          className="mt-1 divide-y divide-border rounded-[4px] border border-border bg-card"
        >
          {entries.map((entry) => (
            <li key={entry.id}>
              <button
                type="button"
                disabled={pick.isPending}
                onClick={() => pick.mutate(entry.id)}
                className="flex w-full items-center gap-3 p-2 text-left hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
              >
                <EntryCover coverImage={entry.cover_image} className="w-9" />
                <span className="min-w-0">
                  <span className="block break-words text-sm font-semibold">{entry.title}</span>
                  <TypeTag type={entry.type} year={entry.year} />
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <p role="status" className="text-[13px] text-muted-foreground">
        {isSettled && entries.length === 0 && (
          <span className="mt-2 block">No está en tu colección.</span>
        )}
      </p>
    </div>
  )
}
