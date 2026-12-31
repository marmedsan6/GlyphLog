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
  const showGoogleButton = Boolean(env.googleClientId)

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    setError(null)

    const invalid = newPasswordError(password, confirmPassword)
    if (invalid) {
      setError(invalid)
      return
    }

    setIsLoading(true)
    try {
      const response = await registerUser({ email, password })
      login(response.access_token)
      if (response.recovery_code) setRecoveryCode(response.recovery_code)
      else navigate('/')
    } catch (err) {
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
      <div className="flex flex-1 items-center justify-center px-4 pb-16">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <p className="text-[10px] text-primary">
              Nuevo socio
            </p>
            <CardTitle className="font-display text-3xl font-extrabold leading-tight tracking-tight">
              Crear cuenta
            </CardTitle>
            <p className="text-sm text-muted-foreground">Empieza a gestionar tu colección</p>
          </CardHeader>
          <CardContent>
          <form onSubmit={handleSubmit} className="space-y-4">
            {error && (
              <div className="bg-destructive/10 rounded-md p-3 text-sm text-destructive">
                {error}
              </div>
            )}
            <div className="space-y-2">
              <Label htmlFor="email">Email</Label>
              <Input
                id="email"
                type="email"
                placeholder="tu@email.com"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                required
              />
            </div>
            <div className="space-y-2">
              <Label htmlFor="password">Contraseña</Label>
              <Input
                id="password"
                type="password"
                placeholder="Mínimo 8 caracteres"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
              />
            </div>
            <div className="space-y-2">
              <Label htmlFor="confirmPassword">Confirmar contraseña</Label>
              <Input
                id="confirmPassword"
                type="password"
                placeholder="Repite la contraseña"
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                required
              />
            </div>
            <Button type="submit" className="w-full" disabled={isLoading}>
              {isLoading ? 'Creando cuenta...' : 'Crear cuenta'}
            </Button>
          </form>
          {showGoogleButton && (
            <>
              <div
                className="my-4 flex items-center gap-3"
                role="separator"
                aria-label="o regístrate con"
              >
                <div className="h-px flex-1 bg-border" />
                <span className="text-xs text-muted-foreground">o</span>
                <div className="h-px flex-1 bg-border" />
              </div>
              <GoogleLoginButton disabled={isLoading} />
            </>
          )}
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
        </CardContent>
        </Card>
      </div>
    </main>
  )
}
