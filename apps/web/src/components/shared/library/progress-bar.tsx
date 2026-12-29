import { cn } from '@/lib/utils'
import { formatShortProgress, getProgressPercent, type ProgressSource } from '@/utils/tracking'

interface ProgressBarProps {
  entry: ProgressSource
  title: string
  className?: string
}

// Sin total no se dibuja nada: no hay proporción que enseñar.
export function ProgressBar({ entry, title, className }: ProgressBarProps) {
  const percent = getProgressPercent(entry)
  if (percent === null) return null

  return (
    <div
      role="progressbar"
      aria-label={`Progreso de ${title}`}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(percent)}
      aria-valuetext={formatShortProgress(entry)}
      className={cn('h-[5px] overflow-hidden rounded-[3px] bg-muted', className)}
    >
      <div className="h-full bg-primary transition-[width]" style={{ width: `${percent}%` }} />
    </div>
  )
}
