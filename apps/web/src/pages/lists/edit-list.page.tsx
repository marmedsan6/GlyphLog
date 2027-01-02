import { Navigate, useNavigate, useParams } from 'react-router-dom'
import { ErrorState } from '@/components/shared/error-state'
import { PageSkeleton } from '@/components/shared/page-skeleton'
import { useList, useUpdateList } from '@/hooks/useLists'
import { toast } from '@/hooks/use-toast'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { ListForm, type ListFormValues } from './list-form'

export function EditListPage() {
  const { id = '' } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const query = useList(id)
  const { mutate: update, isPending } = useUpdateList(id)

  const list = query.data?.pages[0]?.list
  const listPath = `/lists/${id}`

  function handleSubmit({ name, kind, filters }: ListFormValues): void {
    update(kind === 'auto' ? { name, filters } : { name }, {
      onSuccess: () => navigate(listPath, { replace: true }),
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido guardar la lista',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  if (query.isLoading) return <PageSkeleton />
  if (!list) {
    return (
      <ErrorState message={getSaveErrorMessage(query.error)} onRetry={() => void query.refetch()} />
    )
  }
  if (list.kind === 'favorites') return <Navigate to={listPath} replace />

  return (
    <ListForm
      key={id}
      title="Editar lista"
      submitLabel="Guardar cambios"
      cancelTo={listPath}
      initial={{ name: list.name, kind: list.kind, filters: list.filters ?? {} }}
      canChooseKind={false}
      isSaving={isPending}
      onSubmit={handleSubmit}
    />
  )
}
