import { GlyphAiError } from '@/components/shared/glyphai-error'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { Bot, Menu } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent } from '@/components/ui/dialog'
import { useAIChat, type AIChatMessage } from '@/hooks/useAIChat'
import {
  CONVERSATIONS_QUERY_KEY,
  useConversation,
  useConversations,
  useDeleteConversation,
} from '@/hooks/useConversations'
import { ChatInput } from '@/components/shared/chat/chat-input'
import { YoutubePanel } from '@/components/shared/chat/youtube-panel'
import { scrollToLatest } from '@/utils/chat-scroll'
import { ChatMessage } from '@/components/shared/chat/chat-message'
import { ChatErrorBoundary } from '@/components/shared/chat-error-boundary'
import { ConversationSidebar, ConversationSidebarContent } from '@/pages/chat/conversation-sidebar'
import { WelcomeScreen } from '@/pages/chat/welcome-screen'

/**
 * Página /chat: experiencia completa de GlyphAI con historial persistente
 * (issue #47). Sidebar de conversaciones + área de chat con streaming.
 *
 * El widget flotante (#46) funciona de forma independiente con su propio
 * estado efímero — esta página usa conversaciones persistentes.
 */
export function ChatPage() {
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [isNewConversation, setIsNewConversation] = useState(true)
  const [isSidebarOpen, setIsSidebarOpen] = useState(false)
  const [isYoutubeOpen, setIsYoutubeOpen] = useState(false)
  const queryClient = useQueryClient()

  const { data: conversationsData, isLoading: isListLoading } = useConversations()
  const { data: conversationDetail } = useConversation(isNewConversation ? null : selectedId)
  const deleteMutation = useDeleteConversation()

  // Historial persistido de la conversación activa, como mensajes iniciales.
  const initialMessages = useMemo<AIChatMessage[]>(
    () =>
      conversationDetail?.messages.map((message) => ({
        id: message.id,
        role: message.role === 'assistant' ? ('assistant' as const) : ('user' as const),
        content: message.content,
        metadata: message.metadata as AIChatMessage['metadata'],
      })) ?? [],
    [conversationDetail]
  )

  const chat = useAIChat(
    isNewConversation ? null : selectedId,
    initialMessages,
    conversationDetail?.truncated
  )
  const scrollRef = useRef<HTMLDivElement>(null)

  // Cuando useAIChat crea una conversación nueva internamente (primer mensaje
  // de chat, YouTube discovery, recomendaciones), sincronizamos el estado del
  // padre para que `initialConversationId` coincida con `conversationIdRef`.
  // Sin esto, el effect de useAIChat detecta un mismatch (null !== "new-id")
  // y resetea todos los mensajes — causando que la página se "congele".
  useEffect(() => {
    if (chat.conversationId && isNewConversation) {
      setSelectedId(chat.conversationId)
      setIsNewConversation(false)
    }
  }, [chat.conversationId, isNewConversation])

  // Refresca el listado cuando la conversación activa cambia (nueva creada,
  // mensaje enviado, etc.) para reflejar título/fecha/orden.
  useEffect(() => {
    if (chat.conversationId) {
      void queryClient.invalidateQueries({ queryKey: [CONVERSATIONS_QUERY_KEY] })
    }
  }, [chat.conversationId, queryClient])

  // Auto-scroll al último mensaje (deltas del streaming incluidos).
  useEffect(() => {
    if (scrollRef.current) scrollToLatest(scrollRef.current, chat.messages)
  }, [chat.messages])

  function handleNew(): void {
    setSelectedId(null)
    setIsNewConversation(true)
    setIsSidebarOpen(false)
    chat.reset()
  }

  function handleSelect(id: string): void {
    setSelectedId(id)
    setIsNewConversation(false)
    setIsSidebarOpen(false)
  }

  function handleDelete(id: string): void {
    deleteMutation.mutate(id, {
      onSuccess: () => {
        if (id === selectedId) handleNew()
      },
    })
  }

  const activeTitle = isNewConversation
    ? 'Nueva conversación'
    : (conversationDetail?.title ?? 'Conversación')
  const isBusy = chat.isStreaming || chat.isGeneratingRecommendations || chat.isGeneratingYoutube
  const showWelcome = chat.messages.length === 0 && !chat.error

  return (
    // En móvil descuenta también la barra inferior, que si no tapa el campo de texto.
    <div className="flex h-[calc(100dvh-10.25rem-env(safe-area-inset-bottom))] overflow-hidden rounded-xl border border-border bg-card lg:h-[calc(100vh-8rem)]">
      {/* Escritorio: columna fija con el historial de conversaciones */}
      <ConversationSidebar
        conversations={conversationsData?.conversations ?? []}
        isLoading={isListLoading}
        selectedId={isNewConversation ? null : selectedId}
        onSelect={handleSelect}
        onNew={handleNew}
        onDelete={handleDelete}
      />

      {/* Móvil: el historial se abre en un cajón superpuesto */}
      <Dialog open={isSidebarOpen} onOpenChange={setIsSidebarOpen}>
        <DialogContent
          className="inset-y-0 left-0 top-0 flex h-full w-64 max-w-[85vw] translate-x-0 translate-y-0 flex-col rounded-none border-r p-0 data-[state=closed]:slide-out-to-left data-[state=open]:slide-in-from-left [&>button]:hidden"
          aria-label="Conversaciones"
        >
          <ConversationSidebarContent
            conversations={conversationsData?.conversations ?? []}
            isLoading={isListLoading}
            selectedId={isNewConversation ? null : selectedId}
            onSelect={handleSelect}
            onNew={handleNew}
            onDelete={handleDelete}
          />
        </DialogContent>
      </Dialog>

      <ChatErrorBoundary>
        <section className="flex min-w-0 flex-1 flex-col">
          <header className="flex items-center gap-2 border-b border-border px-4 py-3">
            <Button
              variant="ghost"
              size="icon"
              className="h-11 w-11 md:hidden"
              onClick={() => setIsSidebarOpen(true)}
              aria-label="Abrir conversaciones"
            >
              <Menu className="h-5 w-5" />
            </Button>
            <Bot className="h-4 w-4 text-primary" />
            <h1 className="truncate text-sm font-semibold">{activeTitle}</h1>
            <span className="ml-auto text-xs text-muted-foreground">
              {chat.isStreaming
                ? 'escribiendo…'
                : chat.isGeneratingRecommendations
                  ? 'generando recomendaciones…'
                  : chat.isGeneratingYoutube
                    ? 'analizando tus canales…'
                    : 'online'}
            </span>
          </header>

          {/* Fuera de la lista: al abrir, el scroll baja al final y arriba no se vería. */}
          {chat.truncated && (
            <p className="border-b border-border px-4 py-2 text-xs text-muted-foreground">
              Conversación larga: solo ves los mensajes más recientes. Los anteriores siguen
              guardados.
            </p>
          )}

          <div ref={scrollRef} className="flex-1 space-y-3 overflow-y-auto p-4">
            {showWelcome ? (
              <WelcomeScreen
                onSuggestion={(text) => void chat.sendMessage(text)}
                onOpenYoutube={() => setIsYoutubeOpen(true)}
              />
            ) : (
              <>
                {chat.messages.map((message) => (
                  <ChatMessage
                    key={message.id}
                    message={message}
                    isStreaming={chat.isStreaming}
                    onDecideProposal={chat.decideProposal}
                  />
                ))}
                {chat.error && (
                  <p className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-sm text-destructive">
                    <GlyphAiError message={chat.error} paused={chat.paused} />
                  </p>
                )}
              </>
            )}
          </div>

          {isYoutubeOpen && (
            <YoutubePanel
              disabled={isBusy}
              onClose={() => setIsYoutubeOpen(false)}
              onAnalyze={(urls) => {
                setIsYoutubeOpen(false)
                void chat.generateYoutubeDiscovery(urls)
              }}
            />
          )}

          <div className="border-t border-border p-3">
            <ChatInput
              value={chat.input}
              onChange={chat.setInput}
              onSend={() => void chat.sendMessage()}
              onGenerateRecommendations={(type) => void chat.generateRecommendations(type)}
              onOpenYoutube={() => setIsYoutubeOpen(true)}
              disabled={isBusy}
              placeholder="Escribe a GlyphAI…"
            />
          </div>
        </section>
      </ChatErrorBoundary>
    </div>
  )
}
