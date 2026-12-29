import type { ReactNode } from 'react'
import { ExternalLink } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { formatFetchedAt, SOURCE_NAMES } from '@/utils/entry-details'
import type { Attribution } from '@/types'

interface DetailBlockProps {
  title: string
  attribution?: Attribution
  children: ReactNode
}

// Bloque de la ficha. Lo que viene de un catálogo dice de cuál y enlaza a la obra allí.
export function DetailBlock({ title, attribution, children }: DetailBlockProps) {
  return (
    <section className="space-y-3">
      <h2 className="font-display text-lg font-extrabold">{title}</h2>
      {children}
      {attribution && (
        <p className="text-xs text-muted-foreground">
          Datos de{' '}
          <a
            href={attribution.source_url}
            target="_blank"
            rel="noopener noreferrer"
            className="underline underline-offset-2 hover:text-foreground"
          >
            {SOURCE_NAMES[attribution.source]}
          </a>
          , {formatFetchedAt(attribution)}
        </p>
      )}
    </section>
  )
}

export function OutLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <Button asChild variant="outline" className="h-11">
      <a href={href} target="_blank" rel="noopener noreferrer">
        {children}
        <ExternalLink aria-hidden="true" />
        <span className="sr-only">(se abre en otra pestaña)</span>
      </a>
    </Button>
  )
}
