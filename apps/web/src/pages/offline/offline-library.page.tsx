import { useEffect, useState } from 'react'
import { RefreshCw, Star, WifiOff } from 'lucide-react'
import { TypeTag } from '@/components/shared/library/type-tag'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type { OfflineLibrary } from '@/lib/offline-library'
import type { EntryListItem, EntryStatus } from '@/types'
import { ENTRY_STATUSES, SECTION_LABELS } from '@/utils/library-params'
import { formatAmount, formatShortProgress } from '@/utils/tracking'

interface OfflineLibraryPageProps {
  library: OfflineLibrary
  /** Vuelve a cargar la app en la dirección que se había pedido. */
  onRetry: () => void
}

/**
 * La biblioteca guardada, solo para consultar (ADR-035). Va fuera del router: sin red
 * no hay sesión, y ninguna otra página serviría de nada. Tampoco lleva portadas, que
 * no se guardan en el dispositivo.
 */
export function OfflineLibraryPage({ library, onRetry }: OfflineLibraryPageProps) {
  const [search, setSearch] = useState('')

  useEffect(() => {
    window.addEventListener('online', onRetry)
    return () => window.removeEventListener('online', onRetry)
  }, [onRetry])

  const wanted = normalize(search)
  const found = library.entries.filter((entry) => normalize(entry.title).includes(wanted))
  const savedAt = new Date(library.savedAt).toLocaleString('es-ES', {
    dateStyle: 'long',
    timeStyle: 'short',
  })

  return (
    <div className="min-h-screen bg-background text-foreground">
      <header className="flex items-center justify-between px-4 py-4 sm:px-6">
        <p className="font-display text-2xl font-extrabold leading-none">GlyphLog</p>
        <ThemeToggle />
      </header>
      <main className="mx-auto w-full max-w-3xl space-y-6 px-4 pb-10 sm:px-6">
        <div className="space-y-3">
          <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">
            Tu biblioteca, sin conexión
          </h1>
          <div className="flex flex-col gap-3 rounded-[4px] border border-border bg-muted p-3 sm:flex-row sm:items-center">
            <p role="status" className="flex flex-1 items-start gap-2 text-sm">
              <WifiOff aria-hidden="true" className="mt-0.5 h-4 w-4 shrink-0" />
              <span>
                No hemos podido conectar. Ves la copia del {savedAt}; para cambiar algo necesitas
                conexión.
              </span>
            </p>
            <Button type="button" variant="outline" className="h-11 shrink-0" onClick={onRetry}>
              <RefreshCw aria-hidden="true" className="mr-2 h-4 w-4" />
              Reintentar
            </Button>
          </div>
        </div>
        {library.entries.length > 0 && (
          <Input
            type="search"
            aria-label="Buscar en tu biblioteca"
            placeholder="Buscar en tu biblioteca"
            className="h-11"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        )}
        {found.length === 0 && (
          <p className="text-sm text-muted-foreground">
            {library.entries.length === 0
              ? 'Tu biblioteca estaba vacía cuando se guardó la copia.'
              : `Nada coincide con «${search.trim()}».`}
          </p>
        )}
        {ENTRY_STATUSES.map((status) => (
          <StatusSection
            key={status}
            status={status}
            entries={found.filter((entry) => entry.status === status)}
          />
        ))}
      </main>
    </div>
  )
}

function StatusSection({ status, entries }: { status: EntryStatus; entries: EntryListItem[] }) {
  if (entries.length === 0) return null
  // En curso, lo último que se tocó; en el resto se busca por el título.
  const sorted = [...entries].sort((a, b) =>
    status === 'watching'
      ? Date.parse(b.updated_at) - Date.parse(a.updated_at)
      : a.title.localeCompare(b.title, 'es')
  )

  return (
    <section aria-labelledby={`offline-${status}`}>
      <h2
        id={`offline-${status}`}
        className="border-b border-border pb-2 font-display text-lg font-extrabold"
      >
        {SECTION_LABELS[status]}{' '}
        <span className="font-sans text-sm font-normal text-muted-foreground">
          {entries.length}
        </span>
      </h2>
      <ul className="divide-y divide-border">
        {sorted.map((entry) => (
          <li key={entry.id} className="flex items-start justify-between gap-4 py-3">
            <div className="min-w-0">
              <p className="break-words text-sm font-semibold">{entry.title}</p>
              <TypeTag type={entry.type} year={entry.year} />
            </div>
            <div className="shrink-0 text-right text-sm tabular-nums text-muted-foreground">
              {!!(entry.current_progress || entry.progress_total) && (
                <p>{formatShortProgress(entry)}</p>
              )}
              {entry.rating != null && (
                <p className="inline-flex items-center gap-1">
                  <Star aria-hidden="true" className="h-3 w-3 fill-current" />
                  <span className="sr-only">Tu nota: </span>
                  {formatAmount(entry.rating)}
                </p>
              )}
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}

/** Sin tildes ni mayúsculas: «pokemon» encuentra «Pokémon». */
function normalize(text: string): string {
  return text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .toLowerCase()
    .trim()
}
