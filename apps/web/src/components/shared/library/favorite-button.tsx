import { Heart } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useListMember } from '@/hooks/useListMember'
import { cn } from '@/lib/utils'
import { FAVORITES_LIST_ID } from '@/services/list.service'

interface FavoriteButtonProps {
  entry: { id: string; title: string; is_favorite: boolean }
  // `cover`: redondo, sobre la portada. `inline`: junto al título. `full`: el de la ficha.
  variant: 'cover' | 'inline' | 'full'
}

export function FavoriteButton({ entry, variant }: FavoriteButtonProps) {
  const { included, toggle } = useListMember({
    listId: FAVORITES_LIST_ID,
    entryId: entry.id,
    included: entry.is_favorite,
  })
  const icon = <Heart aria-hidden="true" className={cn('h-4 w-4', included && 'fill-current')} />

  if (variant === 'full') {
    return (
      <Button
        type="button"
        variant="outline"
        className={cn('h-11 w-full', included && '[&_svg]:text-primary')}
        aria-pressed={included}
        onClick={toggle}
      >
        {icon}
        {included ? 'En favoritas' : 'Añadir a favoritas'}
      </Button>
    )
  }

  return (
    <button
      type="button"
      aria-pressed={included}
      aria-label={`${included ? 'Quitar de favoritas' : 'Añadir a favoritas'}: ${entry.title}`}
      onClick={toggle}
      className={cn(
        'grid h-11 touch-manipulation place-items-center rounded-[3px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
        included ? 'text-primary' : 'text-muted-foreground',
        variant === 'cover' ? 'absolute right-1 top-1 z-10 w-11' : '-mr-1.5 w-9 shrink-0'
      )}
    >
      {variant === 'cover' ? (
        <span className="grid h-8 w-8 place-items-center rounded-full bg-card">{icon}</span>
      ) : (
        icon
      )}
    </button>
  )
}
