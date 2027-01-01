import { useState } from 'react'
import { Link } from 'react-router-dom'
import { List, Plus } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { useEntryLists } from '@/hooks/useLists'
import { useListMember } from '@/hooks/useListMember'
import type { ListMembership } from '@/services/list.service'

function ListOption({ list, entryId }: { list: ListMembership; entryId: string }) {
  const { included, toggle } = useListMember({
    listId: list.id,
    entryId,
    included: list.included,
  })
  return (
    <DropdownMenuCheckboxItem
      checked={included}
      onCheckedChange={toggle}
      // Sigue abierto: se puede meter la obra en varias listas de una vez.
      onSelect={(event) => event.preventDefault()}
      className="min-h-11 cursor-pointer"
    >
      <span className="min-w-0 break-words">{list.name}</span>
    </DropdownMenuCheckboxItem>
  )
}

// Las listas que llena la persona. Las que se llenan solas no salen: las manda su filtro.
export function AddToList({ entryId }: { entryId: string }) {
  const [open, setOpen] = useState(false)
  const { data: lists, isLoading, isError } = useEntryLists(entryId, open)

  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="outline" className="h-11 w-full">
          <List aria-hidden="true" />
          Añadir a lista
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent className="max-h-[min(20rem,var(--radix-dropdown-menu-content-available-height))] w-[var(--radix-dropdown-menu-trigger-width)] overflow-y-auto">
        {isLoading && (
          <p role="status" className="px-2 py-3 text-sm text-muted-foreground">
            Cargando tus listas…
          </p>
        )}
        {isError && (
          <p role="alert" className="px-2 py-3 text-sm text-destructive">
            No se pudieron cargar tus listas.
          </p>
        )}
        {lists?.map((list) => (
          <ListOption key={list.id} list={list} entryId={entryId} />
        ))}
        <DropdownMenuItem asChild className="min-h-11 cursor-pointer">
          <Link to="/lists/new">
            <Plus aria-hidden="true" className="h-4 w-4" />
            Nueva lista
          </Link>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
