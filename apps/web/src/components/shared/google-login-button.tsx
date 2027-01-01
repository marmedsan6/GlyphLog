import { Button } from '@/components/ui/button'
import { useToast } from '@/hooks/use-toast'

// getRandomValues también funciona en HTTP al probar desde la red local.
function randomId() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) =>
    byte.toString(16).padStart(2, '0')
  ).join('')
}

export interface GoogleLoginButtonProps {
  /** Deshabilita el botón sin deshabilitar visualmente el resto del formulario. */
  disabled?: boolean
  linkAccount?: boolean
  /** Clases adicionales de Tailwind para personalizar el botón. */
  className?: string
}

/**
 * Botón "Continuar con Google" que redirige al flujo oficial de OAuth2/OIDC.
 *
 * Ventajas de esta solución:
 * 1. Totalmente independiente del script gsi/client de Google.
 * 2. Evita problemas de cookies de terceros, bloqueadores de anuncios o el estado de sesión de Google.
 * 3. Redirige limpiamente de vuelta a /login con el `id_token` en el fragmento hash de la URL.
 * 4. Soporta todos los navegadores móviles y de escritorio de forma robusta.
 */
export function GoogleLoginButton({ disabled = false, className = '', linkAccount = false }: GoogleLoginButtonProps) {
  const { toast } = useToast()

  function handleClick() {
    const clientId = import.meta.env.VITE_GOOGLE_CLIENT_ID as string | undefined
    if (!clientId) {
      toast({
        title: 'Google no disponible',
        description: 'El ID de cliente de Google no está configurado.',
        variant: 'destructive',
      })
      return
    }

    const redirectUri = encodeURIComponent(`${window.location.origin}/login`)
    // Generar un nonce aleatorio para cumplir con OIDC
    const nonce = randomId()
    const state = linkAccount ? 'link-' + randomId() : ''
    if (linkAccount) sessionStorage.setItem('google-link-state', state)
    else sessionStorage.removeItem('google-link-state')

    // Redirigir a Google OAuth2 Consent Screen (flujo implícito OpenID Connect)
    window.location.href = `https://accounts.google.com/o/oauth2/v2/auth?client_id=${clientId}&redirect_uri=${redirectUri}&response_type=id_token&scope=openid%20email%20profile&nonce=${nonce}${state ? '&state=' + state : ''}`
  }

  if (linkAccount) {
    return (
      <Button type="button" className="h-11" variant={disabled ? 'outline' : 'default'} disabled={disabled} onClick={handleClick}>
        Vincular
      </Button>
    )
  }

  return (
    <Button
      type="button"
      variant="outline"
      className={`w-full ${className}`}
      onClick={handleClick}
      disabled={disabled}
      aria-label="Continuar con Google"
    >
      {/* Ícono oficial de Google */}
      <svg className="mr-2 h-4 w-4" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
        <path
          fill="#4285F4"
          d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z"
        />
        <path
          fill="#34A853"
          d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z"
        />
        <path
          fill="#FBBC05"
          d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z"
        />
        <path
          fill="#EA4335"
          d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z"
        />
      </svg>
      Continuar con Google
    </Button>
  )
}
