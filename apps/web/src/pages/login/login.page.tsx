import { useState, useEffect } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { isAxiosError } from 'axios'
import { useAuth } from '@/hooks/useAuth'
import { loginUser, loginWithGoogle } from '@/services/auth.service'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { GoogleLoginButton } from '@/components/shared/google-login-button'
import { env } from '@/lib/env'
import { ForgotPasswordModal } from '@/components/shared/forgot-password-modal'

export function LoginPage() {
  const navigate = useNavigate()
  const [searchParams] = useSearchParams()
  const { login } = useAuth()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isLoading, setIsLoading] = useState(false)

  // Estados para recuperación de contraseña
  const [isForgotPasswordOpen, setIsForgotPasswordOpen] = useState(false)

  const sessionExpired = searchParams.get('sessionExpired') === '1'
  const showGoogleButton = Boolean(env.googleClientId)

  useEffect(() => {
    async function handleGoogleCallback(idToken: string) {
      setIsLoading(true)
      setError(null)
      try {
        const response = await loginWithGoogle(idToken)
        login(response.access_token)
        navigate('/collection')
      } catch (err) {
        if (isAxiosError(err) && err.response?.data?.detail) {
          setError(err.response.data.detail)
        } else {
          setError('Error al iniciar sesión con Google. Inténtalo de nuevo.')
        }
      } finally {
        setIsLoading(false)
      }
    }

    const hash = window.location.hash
    if (hash) {
      const params = new URLSearchParams(hash.substring(1))
      const idToken = params.get('id_token')
      if (idToken) {
        // Limpiar el hash de la URL para seguridad
        window.history.replaceState(null, '', window.location.pathname + window.location.search)

        void handleGoogleCallback(idToken)
      }
    }
  }, [login, navigate])

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    setError(null)

    if (!email || !password) {
      setError('Email y contraseña son obligatorios')
      return
    }

    setIsLoading(true)
    try {
      const response = await loginUser({ email, password })
      login(response.access_token)
      navigate('/collection')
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

  return (
    <main className="flex min-h-screen flex-col bg-background">
      <header className="flex items-center justify-between px-6 py-4 sm:px-10">
        <Link to="/" className="font-serif text-2xl leading-none text-foreground">
          GlyphLog
        </Link>
        <ThemeToggle />
      </header>
      <div className="flex flex-1 items-center justify-center px-4 pb-16">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <p className="font-mono text-[10px] uppercase tracking-[0.28em] text-primary">
              Ficha de socio
            </p>
            <h1 className="font-serif text-3xl font-semibold leading-tight tracking-tight">
              Iniciar sesión
            </h1>
            <p className="text-sm text-muted-foreground">Accede a tu colección</p>
          </CardHeader>
          <CardContent>
          <form onSubmit={handleSubmit} className="space-y-4">
            {sessionExpired && (
              <div className="rounded-md bg-amber-100 p-3 text-sm text-amber-800">
                Tu sesión expiró. Vuelve a iniciar sesión para continuar.
              </div>
            )}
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
                placeholder="Tu contraseña"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
              />
            </div>
            <Button type="submit" className="w-full" disabled={isLoading}>
              {isLoading ? 'Iniciando sesión...' : 'Iniciar sesión'}
            </Button>
          </form>
          {showGoogleButton && (
            <>
              <div
                className="my-4 flex items-center gap-3"
                role="separator"
                aria-label="o continúa con"
              >
                <div className="h-px flex-1 bg-border" />
                <span className="text-xs uppercase text-muted-foreground">o</span>
                <div className="h-px flex-1 bg-border" />
              </div>
              <GoogleLoginButton disabled={isLoading} />
            </>
          )}
          <div className="mt-4 space-y-2 text-center text-sm">
            <p className="text-muted-foreground">
              ¿No tienes cuenta?{' '}
              <Link to="/register" className="text-foreground underline hover:no-underline">
                Regístrate
              </Link>
            </p>
            <p>
              <button
                type="button"
                onClick={() => setIsForgotPasswordOpen(true)}
                className="text-xs text-muted-foreground underline hover:text-foreground hover:no-underline"
              >
                ¿Olvidaste tu contraseña?
              </button>
            </p>
            <p>
              <Link to="/privacy" className="text-xs text-muted-foreground underline hover:no-underline">
                Privacidad
              </Link>
            </p>
          </div>
        </CardContent>
      </Card>
      <ForgotPasswordModal
        isOpen={isForgotPasswordOpen}
        onClose={() => setIsForgotPasswordOpen(false)}
      />
      </div>
    </main>
  )
}
