import { useEffect, useState } from 'react'
import { Link, useLocation, useNavigate } from 'react-router-dom'
import { AuthShell } from '@/components/shared/auth-shell'
import { Captcha } from '@/components/shared/captcha'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { env } from '@/lib/env'
import { recoverWithLink, requestRecoveryLink } from '@/services/account.service'
import { getSaveErrorMessage, hasErrorCode } from '@/utils/api-errors'
import { readLinkToken } from '@/utils/link-token'
import { newPasswordError } from '@/utils/new-password'

type Step = 'request' | 'sent' | 'link' | 'expired' | 'done'

/** Recuperar la cuenta con un enlace por correo. */
export function RecoverPage() {
  const navigate = useNavigate()
  const { hash } = useLocation()
  const [token, setToken] = useState(() => readLinkToken(hash))
  const [step, setStep] = useState<Step>(token ? 'link' : 'request')

  // El enlace sale de la barra de direcciones y del historial en cuanto se lee. También puede
  // llegar con esta página ya abierta.
  useEffect(() => {
    const received = readLinkToken(hash)
    if (!received) return
    setToken(received)
    setStep('link')
    navigate('/recover', { replace: true })
  }, [hash, navigate])

  return (
    <AuthShell title="Recuperar la cuenta">
      {step === 'request' && (
        <RequestForm onSent={() => setStep('sent')} />
      )}
      {step === 'sent' && (
        <div className="space-y-2">
          <p role="status" className="text-sm leading-relaxed">
            Si hay una cuenta con ese correo, te llegará un enlace en unos minutos. Vale una hora y
            una sola vez.
          </p>
          <button type="button" className="min-h-11 w-full text-sm underline hover:no-underline" onClick={() => setStep('request')}>
            No me llega
          </button>
        </div>
      )}
      {step === 'link' && (
        <LinkForm
          token={token}
          onChanged={() => setStep('done')}
          onExpired={() => setStep('expired')}
        />
      )}
      {step === 'expired' && (
        <div className="space-y-2">
          <p role="alert" className="pb-2 text-sm leading-relaxed">
            Este enlace ya no vale: ha caducado o ya se ha usado. Pide otro y usa el último que te
            llegue.
          </p>
          <Button type="button" className="h-11 w-full" onClick={() => setStep('request')}>
            Pedir otro enlace
          </Button>
        </div>
      )}
      {step === 'done' ? (
        <div className="space-y-5">
          <p role="status" className="text-sm leading-relaxed">
            Contraseña cambiada. Ya puedes entrar con la nueva.
          </p>
          <Button asChild className="h-11 w-full">
            <Link to="/login" replace>
              Ir a iniciar sesión
            </Link>
          </Button>
        </div>
      ) : (
        <p className="mt-2 text-center text-sm">
          <Link to="/login" className="text-foreground underline hover:no-underline">
            Volver a iniciar sesión
          </Link>
        </p>
      )}
    </AuthShell>
  )
}

function RequestForm({ onSent }: { onSent: () => void }) {
  const [email, setEmail] = useState('')
  const [captcha, setCaptcha] = useState('')
  const [attempt, setAttempt] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [isSending, setIsSending] = useState(false)
  const needsCaptcha = Boolean(env.turnstileSiteKey) && !captcha

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    if (isSending || needsCaptcha) return
    setError(null)
    setIsSending(true)
    try {
      await requestRecoveryLink({ email, captcha_token: captcha || undefined })
      onSent()
    } catch (err) {
      // Cada comprobación de Cloudflare vale para un solo intento.
      setCaptcha('')
      setAttempt((value) => value + 1)
      setError(getSaveErrorMessage(err))
      setIsSending(false)
    }
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <FormError message={error} />
      <Field
        id="email"
        label="Email"
        type="email"
        autoComplete="username"
        placeholder="tu@email.com"
        value={email}
        onChange={setEmail}
      />
      {env.turnstileSiteKey && <Captcha key={attempt} action="recover" onToken={setCaptcha} />}
      <Button type="submit" className="h-11 w-full" disabled={isSending || needsCaptcha}>
        {isSending ? 'Enviando…' : 'Enviarme un enlace'}
      </Button>
    </form>
  )
}

interface LinkFormProps {
  token: string
  onChanged: () => void
  onExpired: () => void
}

function LinkForm({ token, onChanged, onExpired }: LinkFormProps) {
  const [password, setPassword] = useState('')
  const [repeated, setRepeated] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isSending, setIsSending] = useState(false)

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    if (isSending) return
    const invalid = newPasswordError(password, repeated)
    setError(invalid)
    if (invalid) return
    setIsSending(true)
    try {
      await recoverWithLink({ token, new_password: password })
      onChanged()
    } catch (err) {
      if (hasErrorCode(err, 'link_invalid')) return onExpired()
      setError(getSaveErrorMessage(err))
      setIsSending(false)
    }
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <FormError message={error} />
      <PasswordFields
        password={password}
        repeated={repeated}
        onPassword={setPassword}
        onRepeated={setRepeated}
      />
      <Button type="submit" className="h-11 w-full" disabled={isSending}>
        {isSending ? 'Cambiando contraseña…' : 'Cambiar contraseña'}
      </Button>
      <SessionsNotice />
    </form>
  )
}

interface PasswordFieldsProps {
  password: string
  repeated: string
  onPassword: (value: string) => void
  onRepeated: (value: string) => void
}

function PasswordFields({ password, repeated, onPassword, onRepeated }: PasswordFieldsProps) {
  return (
    <>
      <Field
        id="new-password"
        label="Contraseña nueva"
        type="password"
        autoComplete="new-password"
        placeholder="Mínimo 8 caracteres"
        value={password}
        onChange={onPassword}
      />
      <Field
        id="repeat-password"
        label="Repite la contraseña nueva"
        type="password"
        autoComplete="new-password"
        value={repeated}
        onChange={onRepeated}
      />
    </>
  )
}

function SessionsNotice() {
  return (
    <p className="text-xs text-muted-foreground">
      Se cerrarán todas tus sesiones y se desconectarán la extensión y los asistentes.
    </p>
  )
}

interface FieldProps {
  id: string
  label: string
  type: string
  autoComplete: string
  placeholder?: string
  value: string
  onChange: (value: string) => void
}

function Field({ id, label, onChange, ...input }: FieldProps) {
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        className="h-11"
        onChange={(event) => onChange(event.target.value)}
        required
        {...input}
      />
    </div>
  )
}

function FormError({ message }: { message: string | null }) {
  if (!message) return null
  return (
    <div role="alert" className="rounded-md bg-destructive/10 p-3 text-sm text-destructive">
      {message}
    </div>
  )
}
