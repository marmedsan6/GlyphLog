import type { ReactNode } from 'react'
import { Check } from 'lucide-react'
import { cn } from '@/lib/utils'

interface SelectableProps {
  title: string
  selected: boolean
  onToggle: () => void
  className?: string
  children: ReactNode
}

// En modo selección toda la tarjeta es la casilla: dentro no hay enlaces ni botones.
export function Selectable({ title, selected, onToggle, className, children }: SelectableProps) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={selected}
      aria-label={title}
      onClick={onToggle}
      className={cn(
        'relative w-full rounded-[4px] text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
        selected && 'ring-2 ring-primary',
        className
      )}
    >
      {children}
      <span
        aria-hidden="true"
        className={cn(
          'absolute right-1.5 top-1.5 flex h-6 w-6 items-center justify-center rounded-[3px] border-2',
          selected
            ? 'border-primary bg-primary text-primary-foreground'
            : 'border-foreground/60 bg-card'
        )}
      >
        {selected && <Check className="h-4 w-4" />}
      </span>
    </button>
  )
}
