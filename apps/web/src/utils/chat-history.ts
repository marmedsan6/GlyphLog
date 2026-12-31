import type { ChatMessageInput } from '@/services/ai.service'

/** Topes de la API por envío (`glyphai_input.rs`): con más, responde 422. */
export const MAX_SENT_MESSAGES = 50
export const MAX_SENT_CHARS = 100_000

/**
 * Lo que se manda a GlyphAI: el mensaje nuevo y los anteriores más recientes que quepan.
 * El hilo entero sigue en pantalla y guardado; aquí solo se elige qué recuerda el modelo.
 */
export function historyToSend(
  previous: readonly ChatMessageInput[],
  message: ChatMessageInput
): ChatMessageInput[] {
  const sent = [message]
  let chars = countChars(message.content)
  for (let index = previous.length - 1; index >= 0; index--) {
    const { role, content } = previous[index]
    // La API rechaza el envío entero si uno de los mensajes está en blanco.
    if (content.trim() === '') continue
    chars += countChars(content)
    if (sent.length === MAX_SENT_MESSAGES || chars > MAX_SENT_CHARS) {
      // Al cortar, el tramo no puede empezar por una respuesta: Bedrock exige que la
      // conversación la abra la persona.
      while (sent[0].role === 'assistant') sent.shift()
      break
    }
    sent.unshift({ role, content })
  }
  return sent
}

/** Como los cuenta la API: un emoji es un carácter, aunque en JavaScript su `length` sea 2. */
function countChars(text: string): number {
  return Array.from(text).length
}
