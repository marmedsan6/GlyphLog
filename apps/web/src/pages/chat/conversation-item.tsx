import { Trash2 } from 'lucide-react'
import { cn } from '@/lib/utils'
import type { ConversationListItem } from '@/services/ai.service'
import { Button } from '@/components/ui/button'
import { relativeDate } from '@/utils/relative-date'

interface ConversationItemProps {
  conversation: ConversationListItem
  isActive: boolean
  onSelect: () => void
  onDelete: () => void
}

/**
 * Item de la sidebar de conversaciones: título, fecha relativa y borrar.
 * El botón de borrar detiene la propagación para no seleccionar el item.
 */
export function ConversationItem({
  conversation,
  isActive,
  onSelect,
  onDelete,
}: ConversationItemProps) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(event) => {
        if (event.key === 'Enter') onSelect()
      }}
      className={cn(
        'group flex cursor-pointer items-center gap-2 rounded-md px-3 py-2 text-sm transition-colors',
        isActive
          ? 'bg-primary/10 text-foreground'
          : 'text-muted-foreground hover:bg-muted hover:text-foreground'
      )}
    >
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium">{conversation.title}</p>
        <p className="text-xs text-muted-foreground">{relativeDate(conversation.updated_at)}</p>
      </div>
      <Button
        variant="ghost"
        size="icon"
        // Siempre a la vista: en una pantalla táctil no existe el hover, y con
        // `opacity-0` la conversación no había forma de borrarla desde el móvil.
        className="h-11 w-11 shrink-0 text-muted-foreground hover:text-destructive"
        aria-label={`Eliminar conversación ${conversation.title}`}
        onClick={(event) => {
          event.stopPropagation()
          onDelete()
        }}
      >
        <Trash2 className="h-3.5 w-3.5 text-destructive" />
      </Button>
    </div>
  )
}
