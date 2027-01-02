import { ListChecks } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { EntrySortSelector } from '@/components/shared/entry-sort-selector'
import { cn } from '@/lib/utils'
import { ENTRY_STATUSES, sectionLabel, statusesFor } from '@/utils/library-params'
import type { EntryStatus, EntryType, SortField, SortOrder } from '@/types'

const TYPE_OPTIONS: { value: EntryType | null; label: string }[] = [
  { value: null, label: 'Todos' },
  { value: 'anime', label: 'Anime' },
  { value: 'manga', label: 'Manga' },
  { value: 'game', label: 'Juego' },
  { value: 'series', label: 'Serie' },
  { value: 'movie', label: 'Película' },
]

interface LibraryFiltersProps {
  type: EntryType | null
  /** Tipos apagados de los que no hay ninguna obra: su filtro no serviría de nada. */
  hiddenTypes?: readonly EntryType[]
  status: EntryStatus | null
  sortBy: SortField
  sortOrder: SortOrder
  selecting: boolean
  onTypeChange: (type: EntryType | null) => void
  onStatusChange: (status: EntryStatus | null) => void
  onSortChange: (sortBy: SortField, sortOrder: SortOrder) => void
  onToggleSelecting: () => void
}

export function LibraryFilters({
  type,
  hiddenTypes = [],
  status,
  sortBy,
  sortOrder,
  selecting,
  onTypeChange,
  onStatusChange,
  onSortChange,
  onToggleSelecting,
}: LibraryFiltersProps) {
  return (
    <div className="flex flex-col gap-2 lg:flex-row lg:items-center lg:justify-between">
      <div className="grid grid-cols-3 gap-1.5 sm:flex" role="group" aria-label="Filtrar por tipo">
        {TYPE_OPTIONS.filter(
          ({ value }) => value === null || value === type || !hiddenTypes.includes(value)
        ).map((option) => (
          <button
            key={option.label}
            type="button"
            onClick={() => onTypeChange(option.value)}
            aria-pressed={type === option.value}
            className={cn(
              'min-h-11 rounded-[3px] border px-3 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              type === option.value
                ? 'border-foreground bg-foreground text-background'
                : 'border-border bg-card text-foreground'
            )}
          >
            {option.label}
          </button>
        ))}
      </div>
      {/* En el móvil el estado ocupa su fila: junto a los botones se quedaba sin sitio. */}
      <div className="grid grid-cols-2 gap-2 sm:flex sm:flex-wrap sm:items-center [&>button]:justify-center">
        <select
          aria-label="Filtrar por estado"
          value={status ?? ''}
          onChange={(event) =>
            onStatusChange(ENTRY_STATUSES.find((item) => item === event.target.value) ?? null)
          }
          className="col-span-2 h-11 min-w-0 rounded-[3px] border border-border bg-card px-2 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <option value="">Todos los estados</option>
          {statusesFor(type).map((item) => (
            <option key={item} value={item}>
              {sectionLabel(type, item)}
            </option>
          ))}
        </select>
        <Button
          type="button"
          variant="outline"
          className="h-11 text-[13px]"
          aria-pressed={selecting}
          onClick={onToggleSelecting}
        >
          <ListChecks aria-hidden="true" />
          Seleccionar
        </Button>
        <EntrySortSelector sortBy={sortBy} sortOrder={sortOrder} onSortChange={onSortChange} />
      </div>
    </div>
  )
}
