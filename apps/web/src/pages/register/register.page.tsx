import { useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { isAxiosError } from 'axios'
import { useAuth } from '@/hooks/useAuth'
import { registerUser } from '@/services/auth.service'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { GoogleLoginButton } from '@/components/shared/google-login-button'
import { LegalLinks } from '@/components/shared/legal-page'
import { RecoveryCode } from '@/components/shared/recovery-code'
import { RegistrationCaptcha } from '@/components/shared/registration-captcha'
import { env } from '@/lib/env'
import { newPasswordError } from '@/utils/new-password'

export function RegisterPage() {
  const navigate = useNavigate()
  const { login } = useAuth()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [confirmPassword, setConfirmPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isLoading, setIsLoading] = useState(false)
  const [recoveryCode, setRecoveryCode] = useState<string | null>(null)
  const [captcha, setCaptcha] = useState('')
  const [attempt, setAttempt] = useState(0)
  const showGoogleButton = Boolean(env.googleClientId)

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (isLoading || (env.turnstileSiteKey && !captcha)) return
    setError(null)

    const invalid = newPasswordError(password, confirmPassword)
    if (invalid) {
      setError(invalid)
      return
    }

    setIsLoading(true)
    try {
      const response = await registerUser({ email, password, captcha_token: captcha || undefined })
      login(response.access_token)
      if (response.recovery_code) setRecoveryCode(response.recovery_code)
      else navigate('/')
    } catch (err) {
      setCaptcha('')
      setAttempt((value) => value + 1)
      if (isAxiosError(err) && err.response?.data?.detail) {
        setError(err.response.data.detail)
      } else {
        setError('Error inesperado. Inténtalo de nuevo.')
      }
    } finally {
      setIsLoading(false)
    }
  }

  if (recoveryCode) {
    return (
      <main className="flex min-h-screen items-center justify-center bg-background px-4 py-10">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">
              Guarda este código
            </h1>
            <p role="status" className="text-sm text-muted-foreground">
              Tu cuenta ya está creada.
            </p>
          </CardHeader>
          <CardContent>
            <RecoveryCode
              code={recoveryCode}
              doneLabel="Entrar en GlyphLog"
              onDone={() => navigate('/')}
            />
          </CardContent>
        </Card>
      </main>
    )
  }

  return (
    <main className="flex min-h-screen flex-col bg-background">
      <header className="flex items-center justify-between px-6 py-4 sm:px-10">
        <Link to="/" className="font-display text-2xl font-extrabold leading-none text-foreground">
          GlyphLog
        </Link>
        <ThemeToggle />
      </header>
      <div className="flex flex-1 items-center justify-center px-4 pb-16 max-[382px]:px-2">
        <div className="w-full max-w-sm">
          <Card className="rounded-[4px]">
            <CardHeader className="items-center pb-5 text-center">
              <CardTitle
                role="heading"
                aria-level={1}
                className="font-display text-3xl font-extrabold leading-tight tracking-tight"
              >
                Crear cuenta
              </CardTitle>
            </CardHeader>
            <CardContent className="max-[365px]:px-2 max-[335px]:px-0">
              <form onSubmit={handleSubmit} className="space-y-4">
                {error && (
                  <div className="rounded-md bg-destructive/10 p-3 text-sm text-destructive">
                    {error}
                  </div>
                )}
                <div className="space-y-2">
                  <Label className="block leading-5" htmlFor="email">
                    Email
                  </Label>
                  <Input
                    className="h-11"
                    id="email"
                    type="email"
                    placeholder="tu@email.com"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    required
                  />
                </div>
                <div className="space-y-2">
                  <Label className="block leading-5" htmlFor="password">
                    Contraseña
                  </Label>
                  <Input
                    className="h-11"
                    id="password"
                    type="password"
                    placeholder="Mínimo 8 caracteres"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    required
                  />
                </div>
                <div className="space-y-2">
                  <Label className="block leading-5" htmlFor="confirmPassword">
                    Confirmar contraseña
                  </Label>
                  <Input
                    className="h-11"
                    id="confirmPassword"
                    type="password"
                    placeholder="Repite la contraseña"
                    value={confirmPassword}
                    onChange={(e) => setConfirmPassword(e.target.value)}
                    required
                  />
                </div>
                {env.turnstileSiteKey && <RegistrationCaptcha key={attempt} onToken={setCaptcha} />}
                <Button
                  type="submit"
                  className="h-11 w-full"
                  disabled={isLoading || Boolean(env.turnstileSiteKey && !captcha)}
                >
                  {isLoading ? 'Creando cuenta...' : 'Crear cuenta'}
                </Button>
              </form>
              {showGoogleButton && (
                <>
                  <div
                    className="my-4 flex items-center gap-3 text-xs"
                    role="separator"
                    aria-label="o regístrate con"
                  >
                    <div className="h-px flex-1 bg-border" />
                    <span className="text-xs text-muted-foreground">o</span>
                    <div className="h-px flex-1 bg-border" />
                  </div>
                  <GoogleLoginButton className="h-11" disabled={isLoading} />
                </>
              )}
            </CardContent>
          </Card>
          <p className="mt-4 text-center text-sm text-muted-foreground">
            ¿Ya tienes cuenta?{' '}
            <Link to="/login" className="text-foreground underline hover:no-underline">
              Inicia sesión
            </Link>
          </p>
          <p className="mt-4 text-center text-xs text-muted-foreground">
            Al crear la cuenta, con correo o con Google, aceptas las condiciones de uso.
          </p>
          <p className="mt-2 flex justify-center gap-3">
            <LegalLinks className="text-xs text-muted-foreground underline hover:no-underline" />
          </p>
        </div>
      </div>
    </main>
  )
}
