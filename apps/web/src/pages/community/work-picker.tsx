import { useState } from 'react'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { TypeTag } from '@/components/shared/library/type-tag'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useDebounce } from '@/hooks/useDebounce'
import { useSearchEntries } from '@/hooks/useSearchEntries'
import type { EntryType } from '@/types'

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
  const linkable = entries.filter((entry) => entry.external_id != null)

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
      {query.length >= 2 && linkable.length > 0 && (
        <ul
          aria-label="Obras de tu colección"
          className="mt-1 divide-y divide-border rounded-[4px] border border-border bg-card"
        >
          {linkable.map((entry) => (
            <li key={entry.id}>
              <button
                type="button"
                onClick={() => {
                  setSearch('')
                  onPick(entry.id, {
                    title: entry.title,
                    type: entry.type,
                    cover_image: entry.cover_image,
                  })
                }}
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
        {isSettled && linkable.length === 0 && (
          <span className="mt-2 block">
            {entries.length > 0
              ? 'Esa obra no está vinculada al catálogo. Vincúlala desde su ficha para poder enlazarla.'
              : 'No está en tu colección.'}
          </span>
        )}
      </p>
    </div>
  )
}
