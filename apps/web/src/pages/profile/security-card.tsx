import { useEffect, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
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
import {
  useChangePassword,
  useRequestEmailConfirmation,
  useUnlinkGoogle,
} from '@/hooks/useAccount'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { newPasswordError } from '@/utils/new-password'
import { GoogleLoginButton } from '@/components/shared/google-login-button'
import { PROFILE_QUERY_KEY } from '@/hooks/useProfile'
import { env } from '@/lib/env'

/** Correo, contraseña y Google. Solo se muestra cuando hay contraseña. */
export function SecurityCard({
  email,
  emailVerified,
  googleLinked,
}: {
  email: string
  emailVerified: boolean
  googleLinked?: boolean
}) {
  const [changing, setChanging] = useState(false)

  return (
    <Card className="mx-2 rounded-[4px] shadow-none sm:mx-0">
      <CardHeader className="p-5 pb-3">
        <CardTitle
          role="heading"
          aria-level={2}
          className="font-sans text-xl font-semibold tracking-normal"
        >
          Cómo entras
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-4 p-5 pt-0">
        {!changing && (
          <ul className="divide-y divide-border text-sm">
            <EmailRow email={email} verified={emailVerified} />
            <li className="flex items-center justify-between py-3">
              Contraseña
              <Button
                type="button"
                className="h-11"
                variant="outline"
                aria-label="Cambiar contraseña"
                onClick={() => setChanging(true)}
              >
                Cambiar
              </Button>
            </li>
            {(env.googleClientId || googleLinked) && (
              <li className="flex items-center justify-between py-3">
                Google
                {googleLinked ? <UnlinkGoogleButton /> : <GoogleLoginButton linkAccount />}
              </li>
            )}
          </ul>
        )}
        {changing && <PasswordForm onClose={() => setChanging(false)} />}
      </CardContent>
    </Card>
  )
}

function EmailRow({ email, verified }: { email: string; verified: boolean }) {
  const request = useRequestEmailConfirmation()
  const sent = request.isSuccess
  const queryClient = useQueryClient()

  // El correo se confirma en otra pestaña o en otro aparato, y el perfil se guarda un rato en el
  // navegador: hasta que esté confirmado se vuelve a mirar al entrar y al volver a esta pestaña.
  useEffect(() => {
    if (verified) return
    const refresh = () => void queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    refresh()
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [queryClient, verified])

  let status = 'Sin confirmar. Hace falta para comentar y publicar.'
  if (verified) status = 'Confirmado'
  else if (sent) status = 'Enlace enviado. Mira también en spam.'

  return (
    <li className="py-3">
      <div className="flex items-center justify-between gap-3">
        <span className="min-w-0">
          <span className="block truncate">{email}</span>
          <span
            role="status"
            className={`text-[13px] ${verified || sent ? 'text-muted-foreground' : 'text-warning'}`}
          >
            {status}
          </span>
        </span>
        {!verified && (
          <Button
            type="button"
            className="h-11 shrink-0"
            variant={sent ? 'outline' : 'default'}
            disabled={sent || request.isPending}
            onClick={() => request.mutate()}
          >
            {sent ? 'Enviado' : 'Enviar enlace'}
          </Button>
        )}
      </div>
      <FormError message={request.isError ? getSaveErrorMessage(request.error) : null} />
    </li>
  )
}

function UnlinkGoogleButton() {
  const [open, setOpen] = useState(false)
  const unlink = useUnlinkGoogle()

  function handleOpenChange(next: boolean): void {
    unlink.reset()
    setOpen(next)
  }

  return (
    <AlertDialog open={open} onOpenChange={handleOpenChange}>
      <AlertDialogTrigger asChild>
        <Button type="button" className="h-11" variant="outline" aria-label="Desvincular Google">
          Desvincular
        </Button>
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>¿Desvincular Google?</AlertDialogTitle>
          <AlertDialogDescription>
            Ya no podrás entrar con Google. Seguirás entrando con tu correo y tu contraseña.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <FormError message={unlink.isError ? getSaveErrorMessage(unlink.error) : null} />
        <AlertDialogFooter>
          <AlertDialogCancel>Cancelar</AlertDialogCancel>
          <AlertDialogAction
            disabled={unlink.isPending}
            onClick={(event) => {
              event.preventDefault()
              unlink.mutate(undefined, { onSuccess: () => setOpen(false) })
            }}
          >
            {unlink.isPending ? 'Desvinculando…' : 'Desvincular'}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

function PasswordForm({ onClose }: { onClose: () => void }) {
  const change = useChangePassword()
  const [current, setCurrent] = useState('')
  const [password, setPassword] = useState('')
  const [repeated, setRepeated] = useState('')
  const [error, setError] = useState<string | null>(null)

  if (change.isSuccess) {
    return (
      <div className="space-y-4">
        <p role="status" className="text-sm font-medium">
          Contraseña cambiada.
        </p>
        <Button type="button" variant="outline" onClick={onClose}>
          Terminar
        </Button>
      </div>
    )
  }

  function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    const invalid = newPasswordError(password, repeated)
    setError(invalid)
    if (invalid) return
    change.mutate(
      { current_password: current, new_password: password },
      { onError: (err) => setError(getSaveErrorMessage(err)) }
    )
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <PasswordField
        id="current-password"
        label="Contraseña actual"
        autoComplete="current-password"
        value={current}
        onChange={setCurrent}
      />
      <PasswordField
        id="new-password"
        label="Contraseña nueva"
        autoComplete="new-password"
        value={password}
        onChange={setPassword}
      />
      <PasswordField
        id="repeat-password"
        label="Repite la contraseña nueva"
        autoComplete="new-password"
        value={repeated}
        onChange={setRepeated}
      />
      <p className="text-xs text-muted-foreground">
        Se cerrarán tus demás sesiones y se desconectarán la extensión y los asistentes.
      </p>
      <FormError message={error} />
      <div className="flex gap-2">
        <Button type="submit" disabled={change.isPending}>
          {change.isPending ? 'Guardando…' : 'Guardar contraseña'}
        </Button>
        <Button type="button" variant="outline" onClick={onClose}>
          Cancelar
        </Button>
      </div>
    </form>
  )
}

interface PasswordFieldProps {
  id: string
  label: string
  autoComplete: string
  value: string
  onChange: (value: string) => void
}

function PasswordField({ id, label, autoComplete, value, onChange }: PasswordFieldProps) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        type="password"
        autoComplete={autoComplete}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        required
      />
    </div>
  )
}

function FormError({ message }: { message: string | null }) {
  if (!message) return null
  return (
    <p role="alert" className="text-sm text-destructive">
      {message}
    </p>
  )
}
