import { WifiOff } from 'lucide-react'
import { useOnlineStatus } from '@/hooks/useOnlineStatus'

// Aviso de que no hay red. Sustituye al silencio: sin esto, abrir la app sin
// cobertura da la sensación de que la biblioteca se ha vaciado (RF-4 de
// SPEC-app-movil.md). Va pegado al borde superior, debajo de la cabecera, y no
// se cierra: mientras dure el corte tiene que seguir viéndose.
export function ConnectionBanner() {
  const online = useOnlineStatus()
  if (online) return null

  return (
    <div
      role="status"
      className="sticky top-0 z-20 flex items-center gap-2 border-b border-border bg-muted px-4 py-2 text-[11px] text-muted-foreground sm:px-6"
    >
      <WifiOff aria-hidden="true" className="h-3.5 w-3.5 shrink-0" />
      <p>
        Sin conexión. Ves la última biblioteca guardada; hasta que vuelva la red no se guarda nada.
      </p>
    </div>
  )
}
