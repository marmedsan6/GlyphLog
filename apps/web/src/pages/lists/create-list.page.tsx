import { useRef, useState, type FormEvent } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { useCreateList, useListGenres, useListPreview } from '@/hooks/useLists'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import type { ListCreate, ListFilters } from '@/services/list.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { getGenreLabel } from '@/utils/genre-labels'
import { ENTRY_TYPES, sectionLabel, statusesFor } from '@/utils/library-params'
import { countWorks, LIST_NAME_MAX_LENGTH, LIST_TYPE_LABELS, MIN_RATINGS } from '@/utils/list-rules'

type Kind = ListCreate['kind']

const KINDS: { value: Kind; label: string; text: string }[] = [
  { value: 'manual', label: 'La lleno yo', text: 'Añades cada obra desde su ficha.' },
  { value: 'auto', label: 'Se llena sola', text: 'Entra lo que cumpla los filtros.' },
]

interface FilterSelectProps {
  id: string
  label: string
  value: string
  // La primera opción no filtra.
  anyLabel: string
  options: { value: string; label: string }[]
  onChange: (value: string) => void
}

function FilterSelect({ id, label, value, anyLabel, options, onChange }: FilterSelectProps) {
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="mb-1.5 block text-sm font-medium">
        {label}
      </label>
      <select
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="h-11 w-full min-w-0 rounded-[3px] border border-border bg-card px-2 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <option value="">{anyLabel}</option>
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </div>
  )
}

export function CreateListPage() {
  const navigate = useNavigate()
  const nameRef = useRef<HTMLInputElement>(null)
  const [name, setName] = useState('')
  const [kind, setKind] = useState<Kind>('auto')
  const [filters, setFilters] = useState<ListFilters>({})
  const isAuto = kind === 'auto'

  const { data: genres = [] } = useListGenres()
  const { data: preview } = useListPreview(filters, isAuto)
  const { mutate: create, isPending } = useCreateList()

  const statuses = statusesFor(filters.type ?? null)
  const genreOptions = genres
    .map((genre) => ({ value: genre, label: getGenreLabel(genre) }))
    .sort((a, b) => a.label.localeCompare(b.label, 'es'))

  function change(next: Partial<ListFilters>): void {
    setFilters((current) => ({ ...current, ...next }))
  }

  function handleType(value: string): void {
    const type = ENTRY_TYPES.find((item) => item === value) ?? null
    // Una película no está «en curso» ni «pausada»: con ese estado no entraría ninguna.
    const keepsStatus = statusesFor(type).some((status) => status === filters.status)
    change({ type, status: keepsStatus ? filters.status : null })
  }

  function handleSubmit(event: FormEvent): void {
    event.preventDefault()
    if (!name.trim()) {
      toast({ title: 'Ponle un nombre' })
      nameRef.current?.focus()
      return
    }
    create(isAuto ? { name, kind, filters } : { name, kind }, {
      onSuccess: (list) => navigate(`/lists/${list.id}`, { replace: true }),
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido crear la lista',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  return (
    <div>
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight text-foreground sm:text-4xl">
          Nueva lista
        </h1>
      </div>

      <form onSubmit={handleSubmit} className="max-w-xl space-y-5">
        <div>
          <label htmlFor="list-name" className="mb-1.5 block text-sm font-medium">
            Nombre
          </label>
          <Input
            id="list-name"
            ref={nameRef}
            value={name}
            onChange={(event) => setName(event.target.value)}
            maxLength={LIST_NAME_MAX_LENGTH}
            placeholder="Para ver con Laura"
            autoComplete="off"
            className="h-11"
          />
        </div>

        <div role="group" aria-labelledby="list-kind">
          <p id="list-kind" className="mb-1.5 text-sm font-medium">
            ¿Cómo se llena?
          </p>
          <div className="grid gap-2 sm:grid-cols-2">
            {KINDS.map((option) => (
              <button
                key={option.value}
                type="button"
                aria-pressed={kind === option.value}
                onClick={() => setKind(option.value)}
                className={cn(
                  'rounded-[4px] border bg-card p-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  kind === option.value
                    ? 'border-foreground ring-1 ring-foreground'
                    : 'border-border'
                )}
              >
                <span className="block text-sm font-semibold">{option.label}</span>
                <span className="text-[13px] text-muted-foreground">{option.text}</span>
              </button>
            ))}
          </div>
        </div>

        {isAuto && (
          <>
            <div className="grid grid-cols-2 gap-3">
              <FilterSelect
                id="list-type"
                label="Tipo"
                anyLabel="Todos"
                value={filters.type ?? ''}
                options={ENTRY_TYPES.map((value) => ({ value, label: LIST_TYPE_LABELS[value] }))}
                onChange={handleType}
              />
              <FilterSelect
                id="list-status"
                label="Estado"
                anyLabel="Todos"
                value={filters.status ?? ''}
                options={statuses.map((value) => ({
                  value,
                  label: sectionLabel(filters.type ?? null, value),
                }))}
                onChange={(value) =>
                  change({ status: statuses.find((item) => item === value) ?? null })
                }
              />
              <FilterSelect
                id="list-genre"
                label="Género"
                anyLabel="Todos"
                value={filters.genre ?? ''}
                options={genreOptions}
                onChange={(value) => change({ genre: value || null })}
              />
              <FilterSelect
                id="list-rating"
                label="Nota mínima"
                anyLabel="Cualquiera"
                value={String(filters.min_rating ?? '')}
                options={MIN_RATINGS.map((value) => ({
                  value: String(value),
                  label: String(value),
                }))}
                onChange={(value) => change({ min_rating: value ? Number(value) : null })}
              />
            </div>
            <div>
              <p role="status" className="mb-2 min-h-5 text-sm text-muted-foreground">
                {preview &&
                  `Ahora mismo ${preview.total === 1 ? 'entra' : 'entran'} ${countWorks(preview.total)}`}
              </p>
              <div aria-hidden="true" className="grid grid-cols-6 gap-2">
                {preview?.covers.map((cover, index) => (
                  <EntryCover key={index} coverImage={cover} />
                ))}
              </div>
            </div>
          </>
        )}

        <div className="flex gap-2">
          <Button type="submit" className="h-11" disabled={isPending}>
            Crear lista
          </Button>
          <Button asChild variant="outline" className="h-11">
            <Link to="/lists">Cancelar</Link>
          </Button>
        </div>
      </form>
    </div>
  )
}
