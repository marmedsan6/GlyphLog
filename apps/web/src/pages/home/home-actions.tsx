import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Link } from 'react-router-dom'
import { X } from 'lucide-react'
import { HomeActionsContext, type HomeNoticeContent } from './home-actions-context'

const NOTICE_DURATION_MS = 8000

export function HomeActionsProvider({ children }: { children: React.ReactNode }) {
  const [notice, setNotice] = useState<HomeNoticeContent | null>(null)
  const [added, setAdded] = useState<ReadonlySet<string>>(new Set())

  const showNotice = useCallback((next: HomeNoticeContent) => setNotice(next), [])
  const closeNotice = useCallback(() => setNotice(null), [])
  const markAdded = useCallback(
    (key: string) => setAdded((current) => new Set(current).add(key)),
    []
  )
  const isAdded = useCallback((key: string) => added.has(key), [added])

  const value = useMemo(
    () => ({ showNotice, isAdded, markAdded }),
    [showNotice, isAdded, markAdded]
  )

  return (
    <HomeActionsContext.Provider value={value}>
      {children}
      <HomeNotice notice={notice} onClose={closeNotice} />
    </HomeActionsContext.Provider>
  )
}

interface HomeNoticeProps {
  notice: HomeNoticeContent | null
  onClose: () => void
}

// La región `status` existe siempre para que el lector de pantalla anuncie el aviso
// al rellenarla. Un aviso sin enlace se cierra solo (salvo con el puntero o el foco
// dentro); uno con enlace se queda hasta que se cierra con la X, para dar tiempo a
// llegar a él con el teclado.
function HomeNotice({ notice, onClose }: HomeNoticeProps) {
  const timer = useRef<number>()

  const stopTimer = useCallback(() => window.clearTimeout(timer.current), [])
  const closesByItself = notice != null && notice.link == null
  const startTimer = useCallback(() => {
    window.clearTimeout(timer.current)
    if (closesByItself) timer.current = window.setTimeout(onClose, NOTICE_DURATION_MS)
  }, [onClose, closesByItself])

  useEffect(() => {
    if (notice) startTimer()
    return stopTimer
  }, [notice, startTimer, stopTimer])

  return (
    <div
      role="status"
      className="pointer-events-none fixed inset-x-0 bottom-6 z-[70] flex justify-center px-4"
    >
      {notice && (
        <div
          className="pointer-events-auto flex items-center gap-3.5 rounded-[4px] bg-[oklch(0.25_0.012_60)] py-2.5 pl-4 pr-2 text-sm text-white shadow-popover"
          onMouseEnter={stopTimer}
          onMouseLeave={startTimer}
          onFocus={stopTimer}
          onBlur={startTimer}
        >
          <span>{notice.message}</span>
          {notice.link && (
            <Link
              to={notice.link.to}
              className="font-semibold text-[oklch(0.8_0.12_60)] underline-offset-4 hover:underline"
            >
              {notice.link.label}
            </Link>
          )}
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar aviso"
            className="rounded-[3px] p-1 text-white/70 hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/60"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      )}
    </div>
  )
}
