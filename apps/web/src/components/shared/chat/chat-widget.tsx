import { lazy, Suspense, useState } from 'react'
import { Bot, X } from 'lucide-react'
import { Button } from '@/components/ui/button'

const ChatWidgetPanel = lazy(async () => ({
  default: (await import('./chat-widget-panel')).ChatWidgetPanel,
}))

export function ChatWidget() {
  const [hasOpened, setHasOpened] = useState(false)
  const [isOpen, setIsOpen] = useState(false)

  function toggle() {
    setHasOpened(true)
    setIsOpen((open) => !open)
  }

  return (
    <>
      <Button
        onClick={toggle}
        size="icon"
        className={
          // En dev, el botón de TanStack Query DevTools ocupa bottom-right:
          // subimos el chat para que no se solapen.
          import.meta.env.DEV
            ? 'fixed bottom-20 right-6 z-50 h-12 w-12 rounded-full shadow-lg'
            : 'fixed bottom-6 right-6 z-50 h-12 w-12 rounded-full shadow-lg'
        }
        aria-label={isOpen ? 'Cerrar chat GlyphAI' : 'Abrir chat GlyphAI'}
        aria-expanded={isOpen}
      >
        {isOpen ? <X className="h-5 w-5" /> : <Bot className="h-5 w-5" />}
      </Button>

      {/* Tras la primera apertura, conserva el historial al cerrar el panel. */}
      {hasOpened && (
        <Suspense
          fallback={
            isOpen && (
              <span role="status" className="sr-only">
                Cargando GlyphAI…
              </span>
            )
          }
        >
          <ChatWidgetPanel isOpen={isOpen} />
        </Suspense>
      )}
    </>
  )
}
