import { cn } from '@/lib/utils'

export interface SwitchOption<T extends string> {
  value: T
  label: string
}

interface SectionSwitchProps<T extends string> {
  label: string
  options: SwitchOption<T>[]
  value: T
  onChange: (value: T) => void
}

// Selector de texto con subrayado en el activo (no pestañas tipo píldora).
export function SectionSwitch<T extends string>({
  label,
  options,
  value,
  onChange,
}: SectionSwitchProps<T>) {
  return (
    <div role="group" aria-label={label} className="flex gap-4 text-sm">
      {options.map((option) => {
        const active = option.value === value
        return (
          <button
            key={option.value}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(option.value)}
            className={cn(
              'rounded-[2px] pb-0.5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              active
                ? 'font-semibold text-foreground shadow-[inset_0_-2px_0_oklch(var(--primary))]'
                : 'text-muted-foreground hover:text-foreground'
            )}
          >
            {option.label}
          </button>
        )
      })}
    </div>
  )
}
