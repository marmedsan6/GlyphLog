import { useState } from 'react'
import { RecoveryCode } from '@/components/shared/recovery-code'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useChangePassword, useRenewRecoveryCode } from '@/hooks/useAccount'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { newPasswordError } from '@/utils/new-password'
import { GoogleLoginButton } from '@/components/shared/google-login-button'
import { env } from '@/lib/env'

type Panel = 'password' | 'code'

/** Contraseña y código de recuperación. Solo se muestra cuando hay contraseña. */
export function SecurityCard({
  hasRecoveryCode,
  googleLinked,
}: {
  hasRecoveryCode: boolean
  googleLinked?: boolean
}) {
  const [panel, setPanel] = useState<Panel | null>(null)
  const close = () => setPanel(null)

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
        {!hasRecoveryCode && !googleLinked && panel !== 'code' && (
          <Alert>
            <AlertDescription>
              Aún no tienes código de recuperación. Sin él, si olvidas la contraseña no podrás
              volver a entrar.
            </AlertDescription>
          </Alert>
        )}
        {panel === null && (
          <ul className="divide-y divide-border text-sm">
            <li className="flex items-center justify-between py-3">
              Contraseña
              <Button
                type="button"
                className="h-11"
                variant="outline"
                aria-label="Cambiar contraseña"
                onClick={() => setPanel('password')}
              >
                Cambiar
              </Button>
            </li>
            {(env.googleClientId || googleLinked) && (
              <li className="flex items-center justify-between py-3">
                Google
                <GoogleLoginButton linkAccount disabled={googleLinked || !env.googleClientId} />
              </li>
            )}
            <li className="flex items-center justify-between gap-2 py-3">
              Código de recuperación
              <Button
                type="button"
                className="h-11"
                variant={hasRecoveryCode ? 'outline' : 'default'}
                aria-label={
                  hasRecoveryCode
                    ? 'Crear otro código de recuperación'
                    : 'Crear código de recuperación'
                }
                onClick={() => setPanel('code')}
              >
                {hasRecoveryCode ? 'Crear otro' : 'Crear'}
              </Button>
            </li>
          </ul>
        )}
        {panel === 'password' && <PasswordForm hasRecoveryCode={hasRecoveryCode} onClose={close} />}
        {panel === 'code' && <RecoveryCodeForm replaces={hasRecoveryCode} onClose={close} />}
      </CardContent>
    </Card>
  )
}

interface PasswordFormProps {
  hasRecoveryCode: boolean
  onClose: () => void
}

function PasswordForm({ hasRecoveryCode, onClose }: PasswordFormProps) {
  const change = useChangePassword()
  // El texto depende de si había código al abrir, no de que ahora ya exista el nuevo.
  const [replacesOld] = useState(hasRecoveryCode)
  const [current, setCurrent] = useState('')
  const [password, setPassword] = useState('')
  const [repeated, setRepeated] = useState('')
  const [error, setError] = useState<string | null>(null)

  if (change.data) {
    return (
      <div className="space-y-4">
        <p role="status" className="text-sm font-medium">
          Contraseña cambiada. Este es tu nuevo código de recuperación
          {replacesOld && ': el anterior ya no vale'}.
        </p>
        <RecoveryCode code={change.data} doneLabel="Terminar" onDone={onClose} />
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
        Se cerrarán tus demás sesiones y se desconectarán la extensión y los asistentes. Después te
        daremos un código de recuperación nuevo
        {replacesOld && ', porque el que tienes dejará de valer'}.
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

function RecoveryCodeForm({ replaces, onClose }: { replaces: boolean; onClose: () => void }) {
  const renew = useRenewRecoveryCode()
  // El texto depende de si había código al abrir, no de que ahora ya exista el nuevo.
  const [replacesOld] = useState(replaces)
  const [password, setPassword] = useState('')

  if (renew.data) {
    return <RecoveryCode code={renew.data} doneLabel="Terminar" onDone={onClose} />
  }

  function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    renew.mutate(password)
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <PasswordField
        id="current-password"
        label="Contraseña actual"
        autoComplete="current-password"
        value={password}
        onChange={setPassword}
      />
      {replacesOld && (
        <p className="text-xs text-muted-foreground">El código que tenías dejará de valer.</p>
      )}
      <FormError message={renew.isError ? getSaveErrorMessage(renew.error) : null} />
      <div className="flex gap-2">
        <Button type="submit" disabled={renew.isPending}>
          {renew.isPending ? 'Generando…' : 'Generar código'}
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
