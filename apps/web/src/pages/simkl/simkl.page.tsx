import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, ExternalLink, Loader2 } from 'lucide-react'
import { Link, useSearchParams } from 'react-router-dom'
import { PROFILE_SETTINGS_PATH } from '@/utils/profile-path'
import { ErrorState } from '@/components/shared/error-state'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { useToast } from '@/hooks/use-toast'
import {
  useConnectSimkl,
  useDisconnectSimkl,
  useFinishSimkl,
  useSendChangesToSimkl,
  useSimklStatus,
} from '@/hooks/useSimkl'
import type { SimklStatus } from '@/services/simkl.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { SimklImport } from './simkl-import'

// Ruta de vuelta de Simkl y, a la vez, su página de ajustes.
export function SimklPage() {
  const [params, setParams] = useSearchParams()
  const { mutateAsync: finish } = useFinishSimkl()
  const [isFinishing, setIsFinishing] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const handled = useRef(false)
  const isReturning = params.has('code') || params.has('error')
  const status = useSimklStatus(!isReturning && !isFinishing)

  useEffect(() => {
    // El código solo sirve una vez y StrictMode repite los efectos.
    if (!isReturning || handled.current) return
    handled.current = true
    const code = params.get('code')
    if (code) {
      setIsFinishing(true)
      finish({ code, state: params.get('state') ?? '', iss: params.get('iss') ?? '' })
        .catch((error: unknown) => setProblem(getSaveErrorMessage(error)))
        .finally(() => setIsFinishing(false))
    } else {
      setProblem(
        params.get('error') === 'access_denied'
          ? 'No has dado permiso en Simkl, así que no se ha conectado nada.'
          : 'Simkl no ha podido completar la conexión. Inténtalo de nuevo.'
      )
    }
    // El código no debe quedarse en la barra de direcciones ni en el historial.
    setParams({}, { replace: true })
  }, [finish, isReturning, params, setParams])

  return (
    <div className="mx-auto max-w-2xl space-y-6">
      <Button asChild variant="outline">
        <Link to={PROFILE_SETTINGS_PATH}>
          <ArrowLeft className="mr-2 h-4 w-4" />
          Volver al perfil
        </Link>
      </Button>

      <div className="space-y-2">
        <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">Simkl</h1>
        <p className="text-sm text-muted-foreground">
          Conecta tu cuenta para traer tu lista de anime, series y películas a GlyphLog y enviar
          allí tus cambios.
        </p>
      </div>

      {problem && (
        <p
          role="alert"
          className="rounded-md border border-destructive/50 bg-destructive/10 p-4 text-sm"
        >
          {problem}
        </p>
      )}

      {isReturning || isFinishing ? (
        <Waiting label="Conectando con Simkl…" />
      ) : status.data ? (
        <Settings status={status.data} />
      ) : status.isError ? (
        <ErrorState
          message={getSaveErrorMessage(status.error)}
          onRetry={() => void status.refetch()}
        />
      ) : (
        <Waiting label="Cargando…" />
      )}
    </div>
  )
}

function Waiting({ label }: { label: string }) {
  return (
    <p role="status" className="flex items-center gap-3 py-8 text-sm text-muted-foreground">
      <Loader2 className="h-5 w-5 animate-spin" aria-hidden="true" />
      {label}
    </p>
  )
}

function Settings({ status }: { status: SimklStatus }) {
  if (!status.available) {
    return (
      <p className="rounded-md border p-6 text-sm text-muted-foreground">
        La conexión con Simkl no está disponible en este servidor.
      </p>
    )
  }
  if (!status.connected) return <ConnectCard />
  if (status.needs_reconnect) {
    return (
      <>
        <ConnectCard expired />
        <DisconnectButton />
      </>
    )
  }
  return (
    <>
      <SimklImport lastImportAt={status.last_import_at} />
      <SendChanges status={status} />
      <DisconnectButton />
    </>
  )
}

function ConnectCard({ expired = false }: { expired?: boolean }) {
  const connect = useConnectSimkl()

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          {expired ? 'Vuelve a conectar tu cuenta' : 'Conecta tu cuenta'}
        </CardTitle>
        <CardDescription>
          {expired
            ? 'Simkl ya no acepta el permiso que diste. Tu biblioteca sigue como estaba. Si enviabas tus cambios, vuelve a activarlo después.'
            : 'Inicias sesión en la página de Simkl: GlyphLog no ve tu contraseña. Conectar no cambia nada en ninguna de las dos listas; después eliges qué hacer.'}
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        {/* Se queda en espera al terminar: el navegador ya está saliendo hacia Simkl. */}
        <Button onClick={() => connect.mutate()} disabled={connect.isPending || connect.isSuccess}>
          {connect.isPending || connect.isSuccess ? (
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
          ) : (
            <ExternalLink className="mr-2 h-4 w-4" />
          )}
          {expired ? 'Volver a conectar' : 'Conectar con Simkl'}
        </Button>
        {connect.isError && (
          <p role="alert" className="text-sm text-destructive">
            {getSaveErrorMessage(connect.error)}
          </p>
        )}
      </CardContent>
    </Card>
  )
}

function SendChanges({ status }: { status: SimklStatus }) {
  const save = useSendChangesToSimkl()
  const reconnect = useConnectSimkl()
  const error = save.error ?? reconnect.error
  const isSlow = useIsSlow(save.isPending)

  return (
    <Card>
      <CardHeader>
        <CardTitle role="heading" aria-level={2}>
          Enviar mis cambios
        </CardTitle>
        <CardDescription>
          Lo que cambies en un anime, una serie o una película se copia a Simkl en un minuto:
          estado, episodios y nota.
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        <div className="flex items-start gap-3">
          <Checkbox
            id="simkl-send"
            className="mt-0.5"
            checked={save.isPending ? save.variables : status.send_changes}
            disabled={!status.can_write || save.isPending}
            onCheckedChange={(checked) => save.mutate(checked === true)}
            aria-describedby="simkl-send-help"
          />
          <div className="space-y-1">
            <label htmlFor="simkl-send" className="cursor-pointer font-medium">
              Enviar a Simkl los cambios que haga desde ahora
            </label>
            <p id="simkl-send-help" className="text-muted-foreground">
              Lo que ya tienes en GlyphLog no se sube. Si borras o reinicias algo aquí, Simkl
              conserva lo que tenías allí.
            </p>
          </div>
        </div>
        {isSlow && (
          <p role="status" className="rounded-md border p-4">
            Está tardando. Si Simkl está renovando la conexión, puede llegar a 20 segundos, y cerrar
            sesión mientras tanto también esperará.
          </p>
        )}
        {status.unsent > 0 && (
          <p className="rounded-md border p-4">
            {status.unsent === 1
              ? 'Hay 1 título cuyo último cambio no se ha copiado entero: Simkl no lo reconoce, lo ha rechazado o es un episodio demasiado nuevo.'
              : `Hay ${status.unsent} títulos cuyo último cambio no se ha copiado entero: Simkl no los reconoce, los ha rechazado o son episodios demasiado nuevos.`}
          </p>
        )}
        {!status.can_write && (
          <div className="space-y-3 rounded-md border p-4">
            <p>
              Simkl solo nos dio permiso para leer tu lista. Para enviar cambios, conecta otra vez.
            </p>
            <Button
              variant="outline"
              size="sm"
              onClick={() => reconnect.mutate()}
              disabled={reconnect.isPending || reconnect.isSuccess}
            >
              Volver a conectar
            </Button>
          </div>
        )}
        {error && (
          <p role="alert" className="text-destructive">
            {getSaveErrorMessage(error)}
          </p>
        )}
      </CardContent>
    </Card>
  )
}

// Guardar suele ser inmediato: el aviso solo aparece si de verdad se hace esperar.
function useIsSlow(isPending: boolean) {
  const [isSlow, setIsSlow] = useState(false)

  useEffect(() => {
    if (!isPending) return
    const timer = setTimeout(() => setIsSlow(true), 2000)
    return () => {
      clearTimeout(timer)
      setIsSlow(false)
    }
  }, [isPending])

  return isSlow
}

function DisconnectButton() {
  const disconnect = useDisconnectSimkl()
  const { toast } = useToast()

  function handleDisconnect() {
    disconnect.mutate(undefined, {
      onSuccess: () => toast({ title: 'Simkl desconectado' }),
      onError: (error) =>
        toast({
          title: 'No se ha podido desconectar',
          description: getSaveErrorMessage(error),
          variant: 'destructive',
        }),
    })
  }

  return (
    <AlertDialog>
      <AlertDialogTrigger asChild>
        <Button
          variant="outline"
          className="text-destructive hover:text-destructive"
          disabled={disconnect.isPending}
        >
          Desconectar Simkl
        </Button>
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>¿Desconectar Simkl?</AlertDialogTitle>
          <AlertDialogDescription>
            GlyphLog borra el permiso y deja de sincronizar. Tu biblioteca y tu lista de Simkl se
            quedan como están.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancelar</AlertDialogCancel>
          <AlertDialogAction onClick={handleDisconnect}>Desconectar</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
