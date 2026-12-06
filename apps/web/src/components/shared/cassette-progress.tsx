import { cn } from '@/lib/utils'
import { formatProgressValue } from '@/utils/progress-labels'
import type { ProgressUnit } from '@/types'

interface CassetteProgressProps {
  current: number | null | undefined
  total: number | null | undefined
  unit: ProgressUnit | null | undefined
  className?: string
}

// Progreso representado como una barra fina de cinta (reel) con porcentaje en mono.
export function CassetteProgress({ current, total, unit, className }: CassetteProgressProps) {
  const percentage = total
    ? Math.min(100, Math.max(0, ((current ?? 0) / total) * 100))
    : 0

  const currentText = formatProgressValue(current, unit)
  const totalText = formatProgressValue(total, unit)

  return (
    <div className={cn('flex items-center justify-between gap-3', className)}>
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <div
          className="h-1.5 w-full max-w-24 overflow-hidden rounded-full bg-muted"
          role="progressbar"
          aria-valuenow={total ? Math.round(percentage) : undefined}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <div
            className="h-full rounded-full bg-primary transition-all duration-300"
            style={{ width: `${percentage}%` }}
          />
        </div>
        <span className="shrink-0 font-mono text-xs text-muted-foreground">
          {total ? `${Math.round(percentage)}%` : '—'}
        </span>
      </div>
      <span className="shrink-0 font-mono text-xs text-foreground">
        {total != null ? `${currentText} / ${totalText}` : currentText}
      </span>
    </div>
  )
}
