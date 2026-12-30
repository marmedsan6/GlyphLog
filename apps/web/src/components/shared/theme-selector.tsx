import { Check } from 'lucide-react'
import { useThemeStore, type ColorTheme } from '@/stores/theme.store'

const OPTIONS: { value: ColorTheme; label: string }[] = [
  { value: 'mando', label: 'Mando de 16 bits' },
  { value: 'metro', label: 'Metro' },
  { value: 'sala-de-cine', label: 'Sala de cine' },
]

/**
 * Selector del tema de color. Son radios nativos ocultos a la vista: el navegador ya da
 * las flechas del teclado, un único punto de tabulación y el anuncio de «1 de 3».
 */
export function ThemeSelector() {
  const colorTheme = useThemeStore((state) => state.colorTheme)
  const setColorTheme = useThemeStore((state) => state.setColorTheme)

  return (
    <fieldset>
      <legend className="sr-only">Tema de color</legend>
      <div className="grid gap-3 sm:grid-cols-3">
        {OPTIONS.map(({ value, label }) => (
          <label key={value} className="group relative cursor-pointer">
            <input
              type="radio"
              name="color-theme"
              value={value}
              checked={colorTheme === value}
              onChange={() => setColorTheme(value)}
              className="peer sr-only"
            />
            <span className="block rounded-[4px] border-2 border-border p-2 transition-colors group-hover:border-muted-foreground peer-checked:border-primary peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-card">
              <ThemePreview theme={value} />
              <span className="mt-2 flex h-5 items-center justify-between gap-2 text-sm font-medium">
                {label}
                {colorTheme === value && (
                  <Check aria-hidden="true" className="h-4 w-4 shrink-0 text-primary" />
                )}
              </span>
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  )
}

// Colección en miniatura. `data-theme` hace que use los tokens de su propio tema, en el
// modo claro u oscuro que esté activo (ver index.css).
function ThemePreview({ theme }: { theme: ColorTheme }) {
  return (
    <span
      data-theme={theme}
      aria-hidden="true"
      className="flex h-24 overflow-hidden rounded-[2px] border border-border bg-background"
    >
      <span className="chrome flex w-1/4 flex-col gap-1.5 border-r border-border p-1.5">
        <span className="h-1.5 rounded-full bg-foreground" />
        <span className="h-1 w-3/4 rounded-full bg-muted-foreground" />
        <span className="h-1 w-3/4 rounded-full bg-muted-foreground" />
        <span className="mt-0.5 h-2.5 rounded-[1px] bg-primary" />
      </span>
      <span className="flex flex-1 flex-col gap-2 p-2">
        <span className="h-2 w-1/2 rounded-full bg-foreground" />
        <span className="grid flex-1 grid-cols-3 gap-1.5">
          {[
            'bg-type-anime',
            'bg-type-manga',
            'bg-type-game',
            'bg-type-series',
            'bg-type-movie',
          ].map((typeColor) => (
            <span
              key={typeColor}
              className="flex flex-col justify-end gap-1 rounded-[1px] border border-border bg-card p-1"
            >
              <span className={`h-2 w-3/4 rounded-[1px] ${typeColor}`} />
              <span className="h-1 rounded-full bg-primary" />
            </span>
          ))}
        </span>
      </span>
    </span>
  )
}
