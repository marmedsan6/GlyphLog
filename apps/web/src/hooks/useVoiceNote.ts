import { useCallback, useEffect, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { SAMPLE_RATE } from '@/voice/engine'
import { downloadVoice, voiceIsDownloaded } from '@/voice/files'
import { likelyNames } from '@/voice/names'
import { openMicrophone, type Recorder } from '@/voice/recorder'
import type { VoiceReply, VoiceRequest } from '@/voice/worker'

export const MAX_SECONDS = 60

export type VoiceStatus =
  | 'idle'
  /** Falta descargar: se pregunta antes. */
  | 'offer'
  | 'downloading'
  | 'download-failed'
  /** Descargado: falta un toque para abrir el micrófono. */
  | 'downloaded'
  | 'starting'
  | 'recording'
  | 'transcribing'

interface Options {
  onText: (text: string) => void
  onProblem: (message: string) => void
}

/**
 * Nota de voz → texto, todo en el dispositivo. Mientras se graba, el audio va por trozos a un
 * worker que ya lo va transcribiendo; al parar queda poco por hacer. No se guarda en ningún sitio.
 */
export function useVoiceNote({ onText, onProblem }: Options) {
  const queryClient = useQueryClient()
  const [status, setStatus] = useState<VoiceStatus>('idle')
  const [progress, setProgress] = useState(0)
  const [seconds, setSeconds] = useState(0)

  const worker = useRef<Worker | null>(null)
  const recorder = useRef<Recorder | null>(null)
  const download = useRef<AbortController | null>(null)
  /** Cambia en cada grabación, y al cancelar: lo que llegue de una anterior se ignora. */
  const session = useRef(0)
  /** Ordena los mensajes: los trozos esperan a que lleguen los títulos. */
  const outbox = useRef<Promise<void>>(Promise.resolve())
  const callbacks = useRef({ onText, onProblem })
  useEffect(() => {
    callbacks.current = { onText, onProblem }
  })

  const closeMicrophone = useCallback(() => {
    recorder.current?.stop()
    recorder.current = null
  }, [])

  const reset = useCallback(() => {
    session.current += 1
    closeMicrophone()
    setStatus('idle')
  }, [closeMicrophone])

  useEffect(
    () => () => {
      session.current += 1
      download.current?.abort()
      recorder.current?.stop()
      recorder.current = null
      worker.current?.terminate()
      worker.current = null
    },
    []
  )

  const send = useCallback((request: VoiceRequest) => {
    outbox.current = outbox.current.then(() => worker.current?.postMessage(request))
  }, [])

  const fail = useCallback(
    (message: string) => {
      reset()
      // Uno nuevo la próxima vez: si el motor no cargó, este ya no se recupera.
      worker.current?.terminate()
      worker.current = null
      callbacks.current.onProblem(message)
    },
    [reset]
  )

  const ensureWorker = useCallback(() => {
    if (worker.current) return
    const created = new Worker(new URL('../voice/worker.ts', import.meta.url), { type: 'module' })
    created.onmessage = ({ data }: MessageEvent<VoiceReply>) => {
      if (data.type === 'error') return fail('No se pudo transcribir. Prueba otra vez.')
      if (data.id !== session.current) return
      setStatus('idle')
      if (data.text) callbacks.current.onText(data.text)
      else callbacks.current.onProblem('No se ha entendido nada. Prueba otra vez.')
    }
    created.onerror = () => fail('No se pudo transcribir. Prueba otra vez.')
    worker.current = created
  }, [fail])

  const finish = useCallback(() => {
    closeMicrophone()
    setStatus('transcribing')
    send({ type: 'finish', id: session.current })
  }, [closeMicrophone, send])

  const record = useCallback(async () => {
    const id = ++session.current
    let samples = 0
    setSeconds(0)
    setStatus('starting')
    ensureWorker()
    outbox.current = likelyNames(queryClient).then((names) => {
      if (id === session.current) {
        worker.current?.postMessage({ type: 'start', names } satisfies VoiceRequest)
      }
    })
    try {
      const opened = await openMicrophone(
        (chunk) => {
          if (id !== session.current || samples >= MAX_SECONDS * SAMPLE_RATE) return
          samples += chunk.length
          setSeconds(Math.floor(samples / SAMPLE_RATE))
          send({ type: 'push', samples: chunk })
          if (samples >= MAX_SECONDS * SAMPLE_RATE) finish()
        },
        () => {
          if (id === session.current) finish()
        }
      )
      if (id !== session.current) return opened.stop()
      recorder.current = opened
      setStatus('recording')
    } catch (error) {
      if (id === session.current) fail(microphoneProblem(error))
    }
  }, [ensureWorker, fail, finish, queryClient, send])

  const start = useCallback(async () => {
    if (await voiceIsDownloaded().catch(() => false)) await record()
    else setStatus('offer')
  }, [record])

  const acceptDownload = useCallback(async () => {
    const controller = new AbortController()
    download.current = controller
    setProgress(0)
    setStatus('downloading')
    try {
      await downloadVoice(setProgress, controller.signal)
      if (!controller.signal.aborted) setStatus('downloaded')
    } catch {
      if (!controller.signal.aborted) setStatus('download-failed')
    }
  }, [])

  const closeDownload = useCallback(() => {
    download.current?.abort()
    setStatus('idle')
  }, [])

  const cancel = useCallback(() => {
    send({ type: 'cancel' })
    reset()
  }, [reset, send])

  return { status, progress, seconds, start, record, acceptDownload, closeDownload, finish, cancel }
}

function microphoneProblem(error: unknown): string {
  const name = error instanceof DOMException ? error.name : ''
  if (name === 'NotAllowedError') return 'Permite usar el micrófono en los ajustes del navegador.'
  if (name === 'NotFoundError') return 'No se encuentra ningún micrófono.'
  return 'No se pudo abrir el micrófono.'
}
