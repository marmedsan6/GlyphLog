import { lazy, Suspense, useState } from 'react'
import { Bot, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'

const ChatWidgetPanel = lazy(async () => ({
  default: (await import('./chat-widget-panel')).ChatWidgetPanel,
}))

interface ChatWidgetProps {
  // En el móvil el botón taparía las acciones de la página; GlyphAI sigue en el menú.
  hiddenOnMobile?: boolean
}

export function ChatWidget({ hiddenOnMobile = false }: ChatWidgetProps) {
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
        className={cn(
          'fixed right-6 z-50 h-12 w-12 rounded-full shadow-lg',
          // En dev, el botón de TanStack Query DevTools ocupa bottom-right:
          // subimos el chat para que no se solapen.
          import.meta.env.DEV ? 'bottom-20' : 'bottom-6',
          // Abierto sigue a la vista: es también el botón de cerrar.
          hiddenOnMobile && !isOpen && 'max-sm:hidden'
        )}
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
