import { cn } from '@/lib/utils'

// Único bloque de carga de la web. Mismo radio, mismo pulso y mismo color en todas
// las pantallas: el hueco que deja el esqueleto tiene el tamaño del contenido real,
// así que al llegar los datos nada salta de sitio.
export function Skeleton({ className }: { className?: string }) {
  return (
    <div aria-hidden="true" className={cn('animate-pulse rounded-[3px] bg-muted', className)} />
  )
}

// El anuncio va en el envoltorio, una sola vez por zona de carga. Los bloques de
// dentro son decorativos y no se leen.
export function SkeletonScreen({
  label,
  className,
  children,
}: {
  label: string
  className?: string
  children: React.ReactNode
}) {
  return (
    <div role="status" aria-busy="true" aria-label={label} className={className}>
      {children}
    </div>
  )
}
