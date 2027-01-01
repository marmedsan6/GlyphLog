import type { AIChatMessage } from '@/hooks/useAIChat'

/**
 * Baja al final del chat. Si el último mensaje trae un listado, se queda donde empieza:
 * abajo del todo solo se verían las últimas tarjetas y las más populares van primero.
 */
export function scrollToLatest(list: HTMLElement, messages: readonly AIChatMessage[]): void {
  const last = messages[messages.length - 1]
  const bubble = list.children[messages.length - 1]
  if (last?.metadata?.listings?.length && bubble) {
    list.scrollTop += bubble.getBoundingClientRect().top - list.getBoundingClientRect().top
  } else {
    list.scrollTop = list.scrollHeight
  }
}
