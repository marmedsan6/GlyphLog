import { cn } from '@/lib/utils'
import { getStatusLabel } from '@/utils/entry-labels'
import type { EntryStatus, EntryType } from '@/types'

interface StatusStampProps {
  type: EntryType
  status: EntryStatus
  className?: string
}

// Etiqueta de estado sobre la portada. Fondo opaco, porque debajo puede haber cualquier imagen.
export function StatusStamp({ type, status, className }: StatusStampProps) {
  const label = getStatusLabel(type, status)

  return (
    <span
      className={cn(
        'inline-flex items-center rounded-[2px] bg-card px-2 py-0.5 text-[10px] font-semibold text-foreground shadow-sm',
        className
      )}
    >
      {label}
    </span>
  )
}
