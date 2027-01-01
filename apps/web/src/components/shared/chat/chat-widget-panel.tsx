import { GlyphAiError } from '@/components/shared/glyphai-error'
import { useEffect, useRef } from 'react'
import { Bot } from 'lucide-react'
import { useAIChat } from '@/hooks/useAIChat'
import { ChatInput } from './chat-input'
import { scrollToLatest } from '@/utils/chat-scroll'
import { ChatMessage } from './chat-message'

export function ChatWidgetPanel({ isOpen }: { isOpen: boolean }) {
  const { messages, input, setInput, isStreaming, error, paused, sendMessage, decideProposal } =
    useAIChat()
  const scrollRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (scrollRef.current) scrollToLatest(scrollRef.current, messages)
  }, [messages, isOpen])

  if (!isOpen) return null

  return (
    <div className="fixed bottom-24 right-6 z-50 flex h-96 w-80 flex-col overflow-hidden rounded-xl border border-border bg-card shadow-2xl">
      <div className="flex items-center gap-2 border-b border-border px-4 py-3">
        <Bot className="h-4 w-4 text-primary" />
        <h2 className="text-sm font-semibold">GlyphAI</h2>
        <span className="ml-auto text-xs text-muted-foreground">
          {isStreaming ? 'escribiendo…' : 'online'}
        </span>
      </div>

      <div ref={scrollRef} className="flex-1 space-y-3 overflow-y-auto p-3">
        {messages.length === 0 && !error && (
          <p className="px-1 text-center text-xs text-muted-foreground">
            Pregúntame sobre tu colección de anime, manga, videojuegos, series y películas.
          </p>
        )}
        {messages.map((message) => (
          <ChatMessage
            key={message.id}
            message={message}
            isStreaming={isStreaming}
            onDecideProposal={decideProposal}
          />
        ))}
        {error && (
          <p className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive">
            <GlyphAiError message={error} paused={paused} />
          </p>
        )}
      </div>

      <div className="border-t border-border p-3">
        <ChatInput
          value={input}
          onChange={setInput}
          onSend={() => void sendMessage()}
          disabled={isStreaming}
        />
      </div>
    </div>
  )
}
