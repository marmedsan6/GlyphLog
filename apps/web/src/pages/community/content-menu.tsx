import { useRef, useState } from 'react'
import { Ellipsis, Flag, Pencil, Trash2 } from 'lucide-react'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'

interface ContentMenuProps {
  // «esta publicación», «la respuesta de laura_m»: distingue un menú de otro al oírlos.
  label: string
  onReport: () => void
  // Solo en lo propio. Sin `onEdit`, no se puede editar ahora mismo.
  own?: {
    onEdit?: () => void
    deleteTitle: string
    deleteWarning: string
    isDeleting: boolean
    onDelete: (close: () => void) => void
  }
}

const ITEM = 'min-h-11 cursor-pointer gap-2.5'

/** Lo que se puede hacer con una publicación o una respuesta: lo propio se edita y se borra; lo ajeno se denuncia. */
export function ContentMenu({ label, onReport, own }: ContentMenuProps) {
  const [isConfirming, setIsConfirming] = useState(false)
  const triggerRef = useRef<HTMLButtonElement>(null)

  return (
    <>
      {/* Sin modo modal: al abrir la confirmación desde aquí, Radix dejaría la página bloqueada. */}
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger
          ref={triggerRef}
          aria-label={`Más opciones de ${label}`}
          className="ml-auto grid h-11 w-11 shrink-0 place-items-center rounded-[3px] text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <Ellipsis aria-hidden="true" className="h-4 w-4" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-44">
          {own?.onEdit && (
            <DropdownMenuItem className={ITEM} onSelect={own.onEdit}>
              <Pencil aria-hidden="true" />
              Editar
            </DropdownMenuItem>
          )}
          {own ? (
            <DropdownMenuItem
              className={`${ITEM} text-destructive focus:text-destructive`}
              onSelect={() => setIsConfirming(true)}
            >
              <Trash2 aria-hidden="true" />
              Borrar
            </DropdownMenuItem>
          ) : (
            <DropdownMenuItem className={ITEM} onSelect={onReport}>
              <Flag aria-hidden="true" />
              Denunciar
            </DropdownMenuItem>
          )}
        </DropdownMenuContent>
      </DropdownMenu>

      {own && (
        <AlertDialog open={isConfirming} onOpenChange={setIsConfirming}>
          <AlertDialogContent
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              triggerRef.current?.focus()
            }}
          >
            <AlertDialogHeader>
              <AlertDialogTitle>{own.deleteTitle}</AlertDialogTitle>
              <AlertDialogDescription>{own.deleteWarning}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>Cancelar</AlertDialogCancel>
              <AlertDialogAction
                disabled={own.isDeleting}
                onClick={(event) => {
                  event.preventDefault()
                  own.onDelete(() => setIsConfirming(false))
                }}
              >
                Borrar
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      )}
    </>
  )
}
