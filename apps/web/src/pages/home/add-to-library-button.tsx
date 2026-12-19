import { Button } from '@/components/ui/button'
import { useAuth } from '@/hooks/useAuth'
import { useCreateEntry } from '@/hooks/useCreateEntry'
import { cn } from '@/lib/utils'
import type { EntryCreate } from '@/types'
import { getApiErrorMessage, isConflictError } from '@/utils/api-errors'
import { useHomeActions } from './home-actions-context'

interface AddToLibraryButtonProps {
  entry: EntryCreate
  label: string
  // «button» para la destacada; «text» para las tarjetas, como en el diseño.
  appearance?: 'button' | 'text'
  // Ya está en la biblioteca: sin botón, salvo si se acaba de añadir en esta visita,
  // que conserva su «Añadido a tu lista» para no quitar de golpe lo que se pulsó.
  inLibrary?: boolean
}

const ADDED_LABEL = 'Añadido a tu lista'

function addedKey(entry: EntryCreate): string {
  return `${entry.external_source}:${entry.type}:${entry.external_id}`
}

const textClass =
  'rounded-[2px] text-[12.5px] font-semibold text-primary hover:underline underline-offset-4 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:no-underline'
// Verde de «Añadido» con 4,5:1 o más sobre fondo y tarjeta en los dos temas
// (claro unos 5,6:1, oscuro unos 7,3:1). --chart-5 no sirve: en oscuro es morado.
const addedTextClass =
  'text-[oklch(0.48_0.12_145)] dark:text-[oklch(0.72_0.13_145)] disabled:opacity-100'

export function AddToLibraryButton({
  entry,
  label,
  appearance = 'text',
  inLibrary = false,
}: AddToLibraryButtonProps) {
  const { isAuthenticated } = useAuth()
  const { showNotice, isAdded, markAdded } = useHomeActions()
  const key = addedKey(entry)
  const createEntry = useCreateEntry({
    onSuccess: () => markAdded(key),
    onError: (error) => {
      // Si ya la tenía, para el usuario el resultado es el mismo que añadirla.
      if (isConflictError(error)) {
        markAdded(key)
        showNotice({ message: 'Ya estaba en tu biblioteca' })
        return
      }
      showNotice({ message: getApiErrorMessage(error) })
    },
  })

  const added = isAdded(key)
  if (inLibrary && !added) return null

  function handleClick(): void {
    if (!isAuthenticated) {
      showNotice({
        message: 'Para guardarlo necesitas una cuenta.',
        link: { to: '/register', label: 'Crear cuenta' },
      })
      return
    }
    createEntry.mutate(entry)
  }

  const text = added ? ADDED_LABEL : label
  // El texto visible («Añadir») es igual en toda la cuadrícula; el nombre accesible
  // dice además qué obra se añade.
  const accessibleName = `${text}: ${entry.title}`
  const disabled = added || createEntry.isPending

  if (appearance === 'button') {
    return (
      <Button
        type="button"
        variant={added ? 'outline' : 'default'}
        onClick={handleClick}
        disabled={disabled}
        aria-busy={createEntry.isPending}
        aria-label={accessibleName}
        className={cn(added && addedTextClass)}
      >
        {text}
      </Button>
    )
  }

  return (
    <button
      type="button"
      onClick={handleClick}
      disabled={disabled}
      aria-busy={createEntry.isPending}
      aria-label={accessibleName}
      className={cn(textClass, added && addedTextClass)}
    >
      {text}
    </button>
  )
}
