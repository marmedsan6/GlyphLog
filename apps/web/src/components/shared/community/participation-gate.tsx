import { useEffect, useId, useState, type FormEvent } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { useRequestEmailConfirmation } from '@/hooks/useAccount'
import { COMMENTS_QUERY_KEY } from '@/hooks/useComments'
import { PROFILE_QUERY_KEY, useProfile, useUpdateProfile } from '@/hooks/useProfile'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { PARTICIPATION_MESSAGES, type ParticipationBlocker } from '@/utils/participation'

const CARD = 'rounded-[4px] border border-border bg-card p-5'
const USERNAME = /^[A-Za-z0-9_]{3,20}$/

/** Lo que falta para poder escribir a otras personas, y cómo resolverlo sin salir de la página. */
export function ParticipationGate({ reason }: { reason: ParticipationBlocker }) {
  if (reason === 'suspended') return <SuspendedCard />
  return reason === 'email' ? <EmailCard /> : <UsernameCard />
}

function SuspendedCard() {
  return (
    <div className={CARD}>
      <p className="font-semibold">{PARTICIPATION_MESSAGES.suspended}</p>
      <p className="mt-1 text-sm text-muted-foreground">
        No puedes publicar, responder, votar, comentar ni enviar solicitudes. Tu colección sigue
        siendo tuya. Si crees que es un error,{' '}
        <Link to="/feedback" className="font-semibold text-primary underline underline-offset-4">
          escríbenos
        </Link>
        .
      </p>
    </div>
  )
}

function EmailCard() {
  const { data: profile } = useProfile()
  const request = useRequestEmailConfirmation()
  const queryClient = useQueryClient()

  // El enlace se abre en otra pestaña o en otro aparato: al volver a esta se mira si ya vale.
  useEffect(() => {
    const refresh = () => {
      void queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
      void queryClient.invalidateQueries({ queryKey: [COMMENTS_QUERY_KEY] })
    }
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [queryClient])

  return (
    <div className={CARD}>
      <p className="font-semibold">{PARTICIPATION_MESSAGES.email}</p>
      <p role="status" className="mb-3 mt-1 break-words text-sm text-muted-foreground">
        {request.isSuccess
          ? 'Enlace enviado. Mira también en spam.'
          : `Te enviamos un enlace a ${profile?.email ?? 'tu correo'}.`}
      </p>
      <Button
        type="button"
        className="h-11"
        disabled={request.isPending || request.isSuccess}
        onClick={() => request.mutate()}
      >
        {request.isSuccess ? 'Enviado' : 'Enviar el enlace'}
      </Button>
      {request.isError && <ErrorText message={getSaveErrorMessage(request.error)} />}
    </div>
  )
}

function UsernameCard() {
  const id = useId()
  const queryClient = useQueryClient()
  const update = useUpdateProfile()
  const [username, setUsername] = useState('')
  const [invalid, setInvalid] = useState(false)

  function handleSubmit(event: FormEvent): void {
    event.preventDefault()
    const name = username.trim()
    setInvalid(!USERNAME.test(name))
    if (!USERNAME.test(name)) return
    update.mutate(
      { username: name },
      {
        onSuccess: () => void queryClient.invalidateQueries({ queryKey: [COMMENTS_QUERY_KEY] }),
      }
    )
  }

  return (
    <form onSubmit={handleSubmit} noValidate className={CARD}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        Elige tu nombre de usuario
      </label>
      <p className="mb-3 text-sm text-muted-foreground">
        Es lo que verán los demás junto a lo que escribas.
      </p>
      <div className="flex gap-2">
        <Input
          id={id}
          value={username}
          onChange={(event) => setUsername(event.target.value)}
          maxLength={20}
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="nombre_de_usuario"
          aria-invalid={invalid}
          aria-describedby={`${id}-rules`}
          className="h-11 min-w-0"
        />
        <Button type="submit" className="h-11 shrink-0" disabled={update.isPending}>
          Guardar
        </Button>
      </div>
      <p
        id={`${id}-rules`}
        role={invalid ? 'alert' : undefined}
        className={`mt-2 text-[13px] ${invalid ? 'text-destructive' : 'text-muted-foreground'}`}
      >
        De 3 a 20 letras sin tilde, números o guiones bajos.
      </p>
      {update.isError && <ErrorText message={getSaveErrorMessage(update.error)} />}
    </form>
  )
}

function ErrorText({ message }: { message: string }) {
  return (
    <p role="alert" className="mt-2 text-sm text-destructive">
      {message}
    </p>
  )
}
