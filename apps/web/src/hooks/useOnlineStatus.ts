import { useEffect, useState } from 'react'

// ¿Hay red ahora mismo? `navigator.onLine` solo distingue «sin conexión» de
// «con conexión», pero es justo lo que hace falta para no prometer datos frescos
// cuando no los hay: un 4G con mala cobertura sigue dando `true`, y en ese caso
// lo que avisa es el propio error de cada consulta.
export function useOnlineStatus(): boolean {
  const [online, setOnline] = useState(() =>
    typeof navigator === 'undefined' ? true : navigator.onLine
  )

  useEffect(() => {
    const goOnline = () => setOnline(true)
    const goOffline = () => setOnline(false)
    window.addEventListener('online', goOnline)
    window.addEventListener('offline', goOffline)
    return () => {
      window.removeEventListener('online', goOnline)
      window.removeEventListener('offline', goOffline)
    }
  }, [])

  return online
}
