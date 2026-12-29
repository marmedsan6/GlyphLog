import { Button } from '@/components/ui/button'

interface SectionErrorProps {
  // «la temporada», «el manga», «los juegos»…
  what: string
  onRetry: () => void
}

export function SectionError({ what, onRetry }: SectionErrorProps) {
  return (
    <div
      role="alert"
      className="flex flex-wrap items-center gap-4 rounded-[4px] border border-border bg-card px-4 py-3 text-sm"
    >
      <p>No hemos podido cargar {what}.</p>
      <Button type="button" variant="outline" size="sm" onClick={onRetry}>
        Reintentar
      </Button>
    </div>
  )
}

// El bloque de carga es el mismo en toda la web.
export { Skeleton as SkeletonBlock } from '@/components/shared/skeleton'

export function SectionLoading({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div role="status" aria-busy="true" aria-label={label}>
      {children}
    </div>
  )
}

export function ExternalLink({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className="font-semibold text-primary underline-offset-4 hover:underline"
    >
      {children}
    </a>
  )
}
