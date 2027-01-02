import { Youtube } from 'lucide-react'
import { useInterests } from '@/hooks/useInterests'
import type { EntryType } from '@/types'

interface WelcomeScreenProps {
  onSuggestion: (text: string) => void
  onOpenYoutube: () => void
}

const SUGGESTIONS: { type: EntryType; text: string }[] = [
  { type: 'anime', text: '¿Qué animes salen esta temporada?' },
  { type: 'game', text: '¿Qué juego encaja con mis gustos?' },
]

const OPTION_CLASS =
  'flex min-h-11 items-center gap-2 rounded-[4px] border border-border px-4 py-2.5 text-left text-sm text-muted-foreground transition-colors hover:border-primary/40 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'

/** Bienvenida de /chat: preguntas para empezar y el acceso a los canales de YouTube. */
export function WelcomeScreen({ onSuggestion, onOpenYoutube }: WelcomeScreenProps) {
  const { isOn } = useInterests()

  return (
    <div className="flex min-h-full flex-col items-center justify-center gap-5 text-center">
      <div>
        <h2 className="font-display text-2xl font-extrabold">Habla con GlyphAI</h2>
        <p className="mt-1 text-sm text-muted-foreground">Conoce tu colección y los catálogos.</p>
      </div>
      <div className="flex w-full max-w-sm flex-col gap-2">
        {SUGGESTIONS.filter(({ type }) => isOn(type)).map(({ text }) => (
          <button
            key={text}
            type="button"
            onClick={() => onSuggestion(text)}
            className={OPTION_CLASS}
          >
            {text}
          </button>
        ))}
        <button type="button" onClick={onOpenYoutube} className={OPTION_CLASS}>
          <Youtube aria-hidden="true" className="h-4 w-4 shrink-0" />
          Mira qué recomiendan mis canales de YouTube
        </button>
      </div>
    </div>
  )
}
