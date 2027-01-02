// Un comentario guarda los trozos tapados entre barras dobles: «Muere ||Ace|| al final».
export const SPOILER_MARK = '||'

const SPOILER = /\|\|([\s\S]+?)\|\|/g
const MARKS = /\|\|/g

export interface TextPart {
  text: string
  hidden: boolean
}

/** Una marca sin pareja se queda como texto: no tapa el resto del comentario. */
export function splitSpoilers(text: string): TextPart[] {
  const parts: TextPart[] = []
  let end = 0
  for (const match of text.matchAll(SPOILER)) {
    if (match.index > end) parts.push({ text: text.slice(end, match.index), hidden: false })
    parts.push({ text: match[1], hidden: true })
    end = match.index + match[0].length
  }
  if (end < text.length) parts.push({ text: text.slice(end), hidden: false })
  return parts
}

/** Igual que la API, que no acepta un comentario hecho solo de marcas. */
export function hasContent(text: string): boolean {
  return text.replace(MARKS, '').trim() !== ''
}

interface Selection {
  text: string
  start: number
  end: number
}

/**
 * Tapa lo seleccionado, o lo destapa si ya lo estaba. Devuelve `null` si no hay nada que tapar.
 * La selección devuelta cubre el mismo texto, para poder deshacerlo con otro toque.
 */
export function toggleSpoiler({ text, start, end }: Selection): Selection | null {
  const covering = [...text.matchAll(SPOILER)].find(
    (match) => start >= match.index && end <= match.index + match[0].length
  )
  if (covering) {
    const from = covering.index
    return {
      text: text.slice(0, from) + covering[1] + text.slice(from + covering[0].length),
      start: from,
      end: from + covering[1].length,
    }
  }

  // Al seleccionar con doble clic se cuela el espacio de al lado.
  const raw = text.slice(start, end)
  const from = start + raw.length - raw.trimStart().length
  const to = end - (raw.length - raw.trimEnd().length)
  const inner = text.slice(from, Math.max(from, to)).replace(MARKS, '')
  if (!inner.trim()) return null
  return {
    text: text.slice(0, from) + SPOILER_MARK + inner + SPOILER_MARK + text.slice(to),
    start: from + SPOILER_MARK.length,
    end: from + SPOILER_MARK.length + inner.length,
  }
}
