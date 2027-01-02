import { useState, useEffect } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { PROFILE_SETTINGS_PATH } from '@/utils/profile-path'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { isAxiosError } from 'axios'
import { useAuth } from '@/hooks/useAuth'
import { linkGoogle, loginUser, loginWithGoogle } from '@/services/auth.service'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Captcha } from '@/components/shared/captcha'
import { GoogleLoginButton } from '@/components/shared/google-login-button'
import { LegalLinks } from '@/components/shared/legal-page'
import { env } from '@/lib/env'
import { takeReturnTo } from '@/lib/return-to'
import { queryClient } from '@/lib/query-client'
import { getSaveErrorMessage, hasErrorCode } from '@/utils/api-errors'
import { toast } from '@/hooks/use-toast'

export function LoginPage() {
  const navigate = useNavigate()
  const [searchParams] = useSearchParams()
  const { login } = useAuth()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isLoading, setIsLoading] = useState(false)
  // La API lo pide tras varios fallos con el mismo correo.
  const [captchaRequired, setCaptchaRequired] = useState(false)
  const [captcha, setCaptcha] = useState('')
  const [attempt, setAttempt] = useState(0)
  const needsCaptcha = captchaRequired && Boolean(env.turnstileSiteKey) && !captcha

  const sessionExpired = searchParams.get('sessionExpired') === '1'
  const showGoogleButton = Boolean(env.googleClientId)

  useEffect(() => {
    const params = new URLSearchParams(window.location.hash.slice(1))
    const idToken = params.get('id_token')
    const state = params.get('state')
    const pending = sessionStorage.getItem('google-link-state')
    if (!idToken && !params.has('error')) return
    window.history.replaceState(null, '', window.location.pathname + window.location.search)

    async function finishLink() {
      sessionStorage.removeItem('google-link-state')
      setIsLoading(true)
      try {
        if (!pending || pending !== state) {
          toast({ title: 'La solicitud de vinculación no es válida.', variant: 'destructive' })
        } else if (!idToken || params.has('error')) {
          toast({ title: 'Se ha cancelado la vinculación de Google.' })
        } else {
          await linkGoogle(idToken)
          await queryClient.invalidateQueries({ queryKey: ['profile'] })
          toast({ title: 'Google vinculado: ya puedes entrar de las dos formas' })
        }
      } catch (err) {
        toast({ title: 'No se pudo vincular Google', description: getSaveErrorMessage(err), variant: 'destructive' })
      } finally {
        navigate(PROFILE_SETTINGS_PATH, { replace: true })
      }
    }

    async function handleGoogleCallback(idToken: string) {
      setIsLoading(true)
      setError(null)
      try {
        const response = await loginWithGoogle(idToken)
        login(response.access_token)
        navigate(takeReturnTo(), { replace: true })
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

    if (pending || state) void finishLink()
    else if (idToken) void handleGoogleCallback(idToken)
  }, [login, navigate])

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (isLoading || needsCaptcha) return
    setError(null)

    if (!email || !password) {
      setError('Email y contraseña son obligatorios')
      return
    }

    setIsLoading(true)
    try {
      const response = await loginUser({ email, password, captcha_token: captcha || undefined })
      login(response.access_token)
      navigate(takeReturnTo(), { replace: true })
    } catch (err) {
      // Cada comprobación de Cloudflare vale para un solo intento.
      setCaptcha('')
      setAttempt((value) => value + 1)
      if (hasErrorCode(err, 'captcha_required')) {
        setCaptchaRequired(true)
        // Sin fallos en esta página, los cometió otra persona: la contraseña puede ser buena.
        setError(
          attempt > 0
            ? 'Email o contraseña incorrectos. Para seguir, comprueba que eres una persona.'
            : 'Para seguir, comprueba que eres una persona.'
        )
      } else if (isAxiosError(err) && err.response?.data?.detail) {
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
        <Link to="/" className="font-display text-2xl font-extrabold leading-none text-foreground">
          GlyphLog
        </Link>
        <ThemeToggle />
      </header>
      <div className="flex flex-1 items-center justify-center px-4 pb-16">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <p className="text-[10px] text-primary">
              Ficha de socio
            </p>
            <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">
              Iniciar sesión
            </h1>
            <p className="text-sm text-muted-foreground">Accede a tu colección</p>
          </CardHeader>
          <CardContent>
          <form onSubmit={handleSubmit} className="space-y-4">
            {sessionExpired && (
              <div className="rounded-md bg-warning/10 p-3 text-sm text-warning">
                Tu sesión expiró. Vuelve a iniciar sesión para continuar.
              </div>
            )}
            {error && (
              <div
                role="alert"
                className="bg-destructive/10 rounded-md p-3 text-sm text-destructive"
              >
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
            {captchaRequired && env.turnstileSiteKey && (
              <Captcha key={attempt} action="login" onToken={setCaptcha} />
            )}
            <Button type="submit" className="w-full" disabled={isLoading || needsCaptcha}>
              {isLoading ? 'Iniciando sesión...' : 'Iniciar sesión'}
            </Button>
            <Link
              to="/recover"
              className="flex min-h-11 items-center justify-center text-sm underline hover:no-underline"
            >
              He olvidado la contraseña
            </Link>
          </form>
          {showGoogleButton && (
            <>
              <div
                className="my-4 flex items-center gap-3"
                role="separator"
                aria-label="o continúa con"
              >
                <div className="h-px flex-1 bg-border" />
                <span className="text-xs text-muted-foreground">o</span>
                <div className="h-px flex-1 bg-border" />
              </div>
              <GoogleLoginButton disabled={isLoading} />
              {/* La primera vez que alguien entra con Google se crea su cuenta. */}
              <p className="mt-2 text-center text-xs text-muted-foreground">
                Si aún no tienes cuenta, se creará y aceptarás las condiciones de uso.
              </p>
            </>
          )}
          <div className="mt-4 space-y-2 text-center text-sm">
            <p className="text-muted-foreground">
              ¿No tienes cuenta?{' '}
              <Link to="/register" className="text-foreground underline hover:no-underline">
                Regístrate
              </Link>
            </p>
            <p className="flex justify-center gap-3">
              <LegalLinks className="text-xs text-muted-foreground underline hover:no-underline" />
            </p>
          </div>
        </CardContent>
      </Card>
      </div>
    </main>
  )
}
