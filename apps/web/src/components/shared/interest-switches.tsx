import { useInterests, useToggleInterest } from '@/hooks/useInterests'
import { cn } from '@/lib/utils'
import { ENTRY_TYPES, TYPE_PLURALS } from '@/utils/entry-labels'

// El mismo control en el diálogo de Inicio y en el perfil.
export function InterestSwitches() {
  const { isOn, canChange } = useInterests()
  const toggle = useToggleInterest()

  return (
    <div>
      <ul className="divide-y divide-border">
        {ENTRY_TYPES.map((type) => {
          const on = isOn(type)
          return (
            <li key={type}>
              <button
                type="button"
                role="switch"
                aria-checked={on}
                disabled={!canChange}
                onClick={() => toggle(type)}
                className="flex min-h-12 w-full items-center justify-between gap-4 rounded-[2px] text-left text-sm font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
              >
                {TYPE_PLURALS[type]}
                <span
                  aria-hidden="true"
                  className={cn(
                    'flex h-6 w-11 shrink-0 items-center rounded-full p-0.5',
                    on ? 'justify-end bg-primary' : 'justify-start bg-input'
                  )}
                >
                  <span className="h-5 w-5 rounded-full bg-background" />
                </span>
              </button>
            </li>
          )
        })}
      </ul>
      <p className="mt-3 text-[13px] leading-relaxed text-muted-foreground">
        Lo que apagues deja de salir en Inicio y en las sugerencias. No se borra nada: lo que ya
        tengas sigue en tu colección.
      </p>
    </div>
  )
}
