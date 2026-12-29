import { useEffect, useState } from 'react'

// La hora actual, puesta al día cada cierto tiempo para las cuentas atrás.
export function useNow(everyMs = 60_000): Date {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), everyMs)
    return () => clearInterval(timer)
  }, [everyMs])
  return now
}
