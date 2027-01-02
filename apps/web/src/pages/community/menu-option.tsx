import type { ReactNode } from 'react'
import { Check } from 'lucide-react'
import { DropdownMenuItem } from '@/components/ui/dropdown-menu'
import { cn } from '@/lib/utils'

interface MenuOptionProps {
  selected: boolean
  onSelect: () => void
  mark?: ReactNode
  // Cuántas publicaciones hay.
  count?: number
  children: ReactNode
}

// El elemento de opción de shadcn reserva el hueco de la izquierda para un punto; aquí va el icono.
export function MenuOption({ selected, onSelect, mark, count, children }: MenuOptionProps) {
  return (
    <DropdownMenuItem
      role="menuitemradio"
      aria-checked={selected}
      onSelect={onSelect}
      className={cn('min-h-11 cursor-pointer gap-2.5', selected && 'font-semibold')}
    >
      {mark}
      <span className="min-w-0 flex-1">{children}</span>
      {count != null && (
        <span className="text-[13px] font-normal tabular-nums text-muted-foreground">{count}</span>
      )}
      <span className="w-4 text-primary">
        {selected && <Check aria-hidden="true" className="h-4 w-4" />}
      </span>
    </DropdownMenuItem>
  )
}
