import { useNavigate } from 'react-router-dom'
import { useCreateList } from '@/hooks/useLists'
import { toast } from '@/hooks/use-toast'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { ListForm, type ListFormValues } from './list-form'

const EMPTY_LIST: ListFormValues = { name: '', kind: 'auto', filters: {} }

export function CreateListPage() {
  const navigate = useNavigate()
  const { mutate: create, isPending } = useCreateList()

  function handleSubmit({ name, kind, filters }: ListFormValues): void {
    create(kind === 'auto' ? { name, kind, filters } : { name, kind }, {
      onSuccess: (list) => navigate(`/lists/${list.id}`, { replace: true }),
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido crear la lista',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  return (
    <ListForm
      title="Nueva lista"
      submitLabel="Crear lista"
      cancelTo="/lists"
      initial={EMPTY_LIST}
      canChooseKind
      isSaving={isPending}
      onSubmit={handleSubmit}
    />
  )
}
