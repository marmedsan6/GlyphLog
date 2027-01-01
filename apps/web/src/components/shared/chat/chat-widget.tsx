import { lazy, Suspense, useState } from 'react'
import { useLocation } from 'react-router-dom'
import { Bot, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'

const ChatWidgetPanel = lazy(async () => ({
  default: (await import('./chat-widget-panel')).ChatWidgetPanel,
}))

export function ChatWidget() {
  const [hasOpened, setHasOpened] = useState(false)
  const [openState, setIsOpen] = useState(false)
  // En la página del chat sobra, y además tapaba el botón de enviar. Se oculta sin
  // desmontarlo para no perder su conversación al volver.
  const onChatPage = useLocation().pathname === '/chat'
  const isOpen = openState && !onChatPage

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
          // En dev, el botón de TanStack Query DevTools ocupa bottom-right y en
          // móvil manda la barra inferior: en los dos casos se sube para no
          // tapar nada.
          import.meta.env.DEV ? 'bottom-20' : 'bottom-6',
          // En móvil no hace falta: GlyphAI ya tiene su sitio en la barra
          // inferior, y el botón flotante tapaba el pie de página.
          'max-lg:hidden',
          onChatPage && 'hidden'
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
