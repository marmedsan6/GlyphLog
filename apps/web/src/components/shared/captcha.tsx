import { useEffect, useRef, useState } from 'react'
import { env } from '@/lib/env'

interface Turnstile {
  render: (node: HTMLElement, options: Record<string, unknown>) => string
  remove: (id: string) => void
}

declare global {
  interface Window {
    turnstile?: Turnstile
  }
}

const SOURCE = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit'

interface CaptchaProps {
  /** La API comprueba que la prueba se hizo para esto y no para otra cosa. */
  action: 'register' | 'recover' | 'login'
  onToken: (token: string) => void
}

export function Captcha({ action, onToken }: CaptchaProps) {
  const container = useRef<HTMLDivElement>(null)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    let widget: string | undefined
    const script =
      document.querySelector<HTMLScriptElement>(`script[src="${SOURCE}"]`) ??
      document.createElement('script')
    function fail() {
      onToken('')
      setFailed(true)
    }
    function render() {
      if (!container.current || !window.turnstile) {
        script.remove()
        return fail()
      }
      widget = window.turnstile.render(container.current, {
        sitekey: env.turnstileSiteKey,
        action,
        size: 'flexible',
        language: 'es',
        callback: (token: string) => {
          setFailed(false)
          onToken(token)
        },
        'expired-callback': () => onToken(''),
        'error-callback': fail,
        'timeout-callback': () => onToken(''),
      })
    }
    if (window.turnstile) render()
    else {
      script.addEventListener('load', render)
      script.addEventListener('error', fail)
      if (!script.isConnected) {
        // Si falla mientras la pantalla está desmontada, tampoco debe quedar un script inerte.
        script.addEventListener('error', () => script.remove(), { once: true })
        script.src = SOURCE
        document.head.appendChild(script)
      }
    }
    return () => {
      script.removeEventListener('load', render)
      script.removeEventListener('error', fail)
      if (widget !== undefined) window.turnstile?.remove(widget)
    }
  }, [action, onToken])

  return (
    <div className="min-h-16">
      <div className="leading-none" ref={container} />
      {failed && (
        <p role="alert">No se pudo cargar la comprobación de Cloudflare. Recarga la página.</p>
      )}
    </div>
  )
}
