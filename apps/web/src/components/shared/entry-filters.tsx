import { cn } from '@/lib/utils'
import type { EntryFilterType } from '@/hooks/useEntries'

interface FilterOption {
  value: EntryFilterType
  label: string
}

const FILTER_OPTIONS: FilterOption[] = [
  { value: 'all', label: 'Todos' },
  { value: 'anime', label: 'Anime' },
  { value: 'manga', label: 'Manga' },
  { value: 'game', label: 'Juego' },
]

interface EntryFiltersProps {
  activeType: EntryFilterType
  onChange: (type: EntryFilterType) => void
}

export function EntryFilters({ activeType, onChange }: EntryFiltersProps) {
  return (
    <div
      className="inline-flex flex-wrap gap-1 rounded-[4px] border border-border bg-muted/50 p-1"
      role="group"
      aria-label="Filtrar por tipo"
    >
      {FILTER_OPTIONS.map((option) => (
        <button
          key={option.value}
          type="button"
          onClick={() => onChange(option.value)}
          aria-pressed={activeType === option.value}
          className={cn(
            'rounded-[3px] px-3 py-1.5 font-mono text-xs uppercase tracking-wider transition-all',
            activeType === option.value
              ? 'bg-card text-foreground shadow-[0_1px_2px_oklch(var(--shadow-ink)/0.12)]'
              : 'text-muted-foreground hover:text-foreground'
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  )
}
