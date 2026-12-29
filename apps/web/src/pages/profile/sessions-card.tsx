import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { useToast } from '@/hooks/use-toast'
import { useRevokeSession, useSessions } from '@/hooks/useAccount'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { describeClient } from '@/utils/describe-client'

/** Navegadores con la sesión abierta. La extensión y los asistentes van en otra tarjeta. */
export function SessionsCard() {
  const { toast } = useToast()
  const { data: sessions, isError, refetch } = useSessions()
  const revoke = useRevokeSession()

  function handleRevoke(id: string) {
    revoke.mutate(id, {
      onSuccess: () => toast({ title: 'Sesión cerrada' }),
      onError: (error) =>
        toast({
          title: 'No se pudo cerrar la sesión',
          description: getSaveErrorMessage(error),
          variant: 'destructive',
        }),
    })
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          Sesiones abiertas
        </CardTitle>
      </CardHeader>
      <CardContent>
        {isError ? (
          <div className="flex flex-wrap items-center gap-3 text-sm">
            <p className="text-destructive">No se pudieron cargar tus sesiones.</p>
            <Button type="button" variant="outline" size="sm" onClick={() => void refetch()}>
              Reintentar
            </Button>
          </div>
        ) : !sessions ? (
          <p role="status" className="py-5 text-sm text-muted-foreground">
            Cargando sesiones…
          </p>
        ) : (
          <ul className="divide-y divide-border">
            {sessions.map((session) => {
              const name = describeClient(session.user_agent)
              return (
                <li key={session.id} className="flex items-center justify-between gap-4 py-3">
                  <div className="min-w-0">
                    <p className="text-sm font-medium">{name}</p>
                    <p className="text-xs text-muted-foreground">
                      {session.current
                        ? 'Esta sesión'
                        : `Último uso: ${new Date(session.last_used_at).toLocaleString('es-ES', { dateStyle: 'medium', timeStyle: 'short' })}`}
                    </p>
                  </div>
                  {!session.current && (
                    <Button
                      type="button"
                      variant="outline"
                      className="min-h-11 shrink-0"
                      aria-label={`Cerrar la sesión de ${name}`}
                      disabled={revoke.isPending && revoke.variables === session.id}
                      onClick={() => handleRevoke(session.id)}
                    >
                      Cerrar
                    </Button>
                  )}
                </li>
              )
            })}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}
