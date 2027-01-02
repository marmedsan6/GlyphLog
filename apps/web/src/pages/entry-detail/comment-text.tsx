import { useState } from 'react'
import { splitSpoilers } from '@/utils/spoiler-text'

// Lo tapado no llega a la página hasta que se pide: así tampoco lo lee un lector de pantalla ni
// lo encuentra el buscador del navegador.
export function CommentText({ text }: { text: string }) {
  return (
    <p className="whitespace-pre-wrap break-words text-[15px] leading-relaxed">
      {splitSpoilers(text).map((part, index) =>
        part.hidden ? <Spoiler key={index} text={part.text} /> : part.text
      )}
    </p>
  )
}

function Spoiler({ text }: { text: string }) {
  const [shown, setShown] = useState(false)
  if (shown) return <span className="rounded-[3px] bg-muted px-1">{text}</span>
  return (
    <button
      type="button"
      onClick={() => setShown(true)}
      className="rounded-[3px] bg-muted px-2 py-0.5 text-sm text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      Spoiler: pulsa para leerlo
    </button>
  )
}
