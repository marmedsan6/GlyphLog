import { useEffect, useState } from 'react'
import { Link, useLocation, useNavigate } from 'react-router-dom'
import { AuthShell } from '@/components/shared/auth-shell'
import { Captcha } from '@/components/shared/captcha'
import { RecoveryCode } from '@/components/shared/recovery-code'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { env } from '@/lib/env'
import { recoverAccount, recoverWithLink, requestRecoveryLink } from '@/services/account.service'
import { getSaveErrorMessage, hasErrorCode } from '@/utils/api-errors'
import { readLinkToken } from '@/utils/link-token'
import { newPasswordError } from '@/utils/new-password'

type Step = 'request' | 'sent' | 'link' | 'expired' | 'code'

const TEXT_BUTTON = 'min-h-11 w-full text-sm underline hover:no-underline'

/** Recuperar la cuenta con un enlace por correo o, como segunda vía, con el código. */
export function RecoverPage() {
  const navigate = useNavigate()
  const { hash } = useLocation()
  const [token, setToken] = useState(() => readLinkToken(hash))
  const [step, setStep] = useState<Step>(token ? 'link' : 'request')
  const [newCode, setNewCode] = useState<string | null>(null)

  // El enlace sale de la barra de direcciones y del historial en cuanto se lee. También puede
  // llegar con esta página ya abierta.
  useEffect(() => {
    const received = readLinkToken(hash)
    if (!received) return
    setToken(received)
    setNewCode(null)
    setStep('link')
    navigate('/recover', { replace: true })
  }, [hash, navigate])

  if (newCode) {
    return (
      <AuthShell
        title="Tu código nuevo"
        status="Contraseña cambiada. Este es tu código de recuperación nuevo; el anterior ya no vale."
      >
        <RecoveryCode
          code={newCode}
          doneLabel="Ir a iniciar sesión"
          onDone={() => navigate('/login', { replace: true })}
        />
      </AuthShell>
    )
  }

  return (
    <AuthShell title="Recuperar la cuenta">
      {step === 'request' && (
        <RequestForm onSent={() => setStep('sent')} onUseCode={() => setStep('code')} />
      )}
      {step === 'sent' && (
        <div className="space-y-2">
          <p role="status" className="text-sm leading-relaxed">
            Si hay una cuenta con ese correo, te llegará un enlace en unos minutos. Vale una hora y
            una sola vez.
          </p>
          <button type="button" className={TEXT_BUTTON} onClick={() => setStep('request')}>
            No me llega
          </button>
        </div>
      )}
      {step === 'link' && (
        <LinkForm token={token} onChanged={setNewCode} onExpired={() => setStep('expired')} />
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
          <button type="button" className={TEXT_BUTTON} onClick={() => setStep('code')}>
            Tengo un código de recuperación
          </button>
        </div>
      )}
      {step === 'code' && (
        <CodeForm onChanged={setNewCode} onUseLink={() => setStep('request')} />
      )}
      <p className="mt-2 text-center text-sm">
        <Link to="/login" className="text-foreground underline hover:no-underline">
          Volver a iniciar sesión
        </Link>
      </p>
    </AuthShell>
  )
}

function RequestForm({ onSent, onUseCode }: { onSent: () => void; onUseCode: () => void }) {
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
      <button type="button" className={TEXT_BUTTON} onClick={onUseCode}>
        Tengo un código de recuperación
      </button>
    </form>
  )
}

interface LinkFormProps {
  token: string
  onChanged: (code: string) => void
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
      onChanged(await recoverWithLink({ token, new_password: password }))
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

interface CodeFormProps {
  onChanged: (code: string) => void
  onUseLink: () => void
}

function CodeForm({ onChanged, onUseLink }: CodeFormProps) {
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const [repeated, setRepeated] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isSending, setIsSending] = useState(false)

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    const invalid = newPasswordError(password, repeated)
    setError(invalid)
    if (invalid) return
    setIsSending(true)
    try {
      onChanged(await recoverAccount({ email, recovery_code: code, new_password: password }))
    } catch (err) {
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
        value={email}
        onChange={setEmail}
      />
      <div className="space-y-2">
        <Label htmlFor="code">Código de recuperación</Label>
        <Input
          id="code"
          className="h-11 font-mono"
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          placeholder="XXXX-XXXX-XXXX-…"
          value={code}
          onChange={(event) => setCode(event.target.value)}
          required
        />
      </div>
      <PasswordFields
        password={password}
        repeated={repeated}
        onPassword={setPassword}
        onRepeated={setRepeated}
      />
      <SessionsNotice />
      <Button type="submit" className="h-11 w-full" disabled={isSending}>
        {isSending ? 'Cambiando contraseña…' : 'Cambiar contraseña'}
      </Button>
      <button type="button" className={TEXT_BUTTON} onClick={onUseLink}>
        Prefiero un enlace por correo
      </button>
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
