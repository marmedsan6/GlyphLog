import { useEffect, useRef, useState } from 'react'
import { Link, useLocation, useNavigate } from 'react-router-dom'
import { AuthShell } from '@/components/shared/auth-shell'
import { Button } from '@/components/ui/button'
import { PROFILE_QUERY_KEY } from '@/hooks/useProfile'
import { queryClient } from '@/lib/query-client'
import { confirmEmail } from '@/services/account.service'
import { getSaveErrorMessage, hasErrorCode } from '@/utils/api-errors'
import { readLinkToken } from '@/utils/link-token'

type State = { step: 'checking' | 'done' | 'expired' } | { step: 'failed'; message: string }

/** Adonde lleva el enlace para confirmar el correo. No hace falta tener la sesión abierta. */
export function ConfirmEmailPage() {
  const { hash } = useLocation()
  const navigate = useNavigate()
  const [token] = useState(() => readLinkToken(hash))
  const [state, setState] = useState<State>({ step: token ? 'checking' : 'expired' })
  // El enlace vale una vez: con dos envíos, el segundo diría que ha caducado.
  const sent = useRef(false)

  async function confirm() {
    setState({ step: 'checking' })
    try {
      await confirmEmail(token)
      setState({ step: 'done' })
      void queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    } catch (err) {
      if (hasErrorCode(err, 'link_invalid')) setState({ step: 'expired' })
      else setState({ step: 'failed', message: getSaveErrorMessage(err) })
    }
  }

  useEffect(() => {
    if (!token || sent.current) return
    sent.current = true
    navigate('/confirm-email', { replace: true })
    void confirm()
    // Solo al abrir el enlace.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  if (state.step === 'checking') {
    return (
      <AuthShell title="Confirmar correo">
        <p role="status" className="text-sm leading-relaxed">
          Confirmando tu correo…
        </p>
      </AuthShell>
    )
  }
  if (state.step === 'done') {
    return (
      <AuthShell title="Correo confirmado">
        <p role="status" className="mb-5 text-sm leading-relaxed">
          Ya puedes comentar y publicar en la comunidad.
        </p>
        <Button asChild className="h-11 w-full">
          <Link to="/">Ir a Inicio</Link>
        </Button>
      </AuthShell>
    )
  }
  if (state.step === 'failed') {
    return (
      <AuthShell title="Confirmar correo">
        <p role="alert" className="mb-5 text-sm leading-relaxed">
          {state.message}
        </p>
        <Button type="button" className="h-11 w-full" onClick={() => void confirm()}>
          Reintentar
        </Button>
      </AuthShell>
    )
  }
  return (
    <AuthShell title="Enlace caducado">
      <p role="alert" className="mb-5 text-sm leading-relaxed">
        Este enlace para confirmar el correo ya no vale. Entra en tu perfil y pide otro.
      </p>
      <Button asChild className="h-11 w-full">
        <Link to="/profile">Ir a mi perfil</Link>
      </Button>
    </AuthShell>
  )
}
