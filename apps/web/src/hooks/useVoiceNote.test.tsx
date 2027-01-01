import { act, renderHook, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { VoiceReply, VoiceRequest } from '@/voice/worker'
import { MAX_SECONDS, useVoiceNote } from './useVoiceNote'

const { files, openMicrophone, stop } = vi.hoisted(() => ({
  files: { voiceIsDownloaded: vi.fn(), downloadVoice: vi.fn() },
  openMicrophone: vi.fn(),
  stop: vi.fn(),
}))
vi.mock('@/voice/files', () => files)
vi.mock('@/voice/names', () => ({ likelyNames: () => Promise.resolve(['Frieren']) }))
vi.mock('@/voice/recorder', () => ({ openMicrophone }))

class FakeWorker {
  static last: FakeWorker
  sent: VoiceRequest[] = []
  onmessage?: (event: { data: VoiceReply }) => void
  terminate = vi.fn()
  constructor() {
    FakeWorker.last = this
  }
  postMessage(request: VoiceRequest) {
    this.sent.push(request)
  }
  reply(data: VoiceReply) {
    act(() => this.onmessage?.({ data }))
  }
  types() {
    return this.sent.map((request) => request.type)
  }
}

let speak: (samples: Float32Array) => void
const onText = vi.fn()
const onProblem = vi.fn()

function setup() {
  const client = new QueryClient()
  return renderHook(() => useVoiceNote({ onText, onProblem }), {
    wrapper: ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  })
}

async function recording() {
  const view = setup()
  await act(() => view.result.current.start())
  expect(view.result.current.status).toBe('recording')
  return view
}

function finishId(): number {
  const request = FakeWorker.last.sent.find((sent) => sent.type === 'finish')
  return request?.type === 'finish' ? request.id : -1
}

describe('useVoiceNote', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.stubGlobal('Worker', FakeWorker)
    files.voiceIsDownloaded.mockResolvedValue(true)
    files.downloadVoice.mockResolvedValue(undefined)
    openMicrophone.mockImplementation((onSamples: typeof speak) => {
      speak = onSamples
      return Promise.resolve({ stop })
    })
  })

  it('no descarga nada sin permiso y no abre el micrófono hasta tenerlo', async () => {
    files.voiceIsDownloaded.mockResolvedValue(false)
    const { result } = setup()

    await act(() => result.current.start())
    expect(result.current.status).toBe('offer')
    expect(files.downloadVoice).not.toHaveBeenCalled()

    await act(() => result.current.acceptDownload())
    expect(result.current.status).toBe('downloaded')
    expect(openMicrophone).not.toHaveBeenCalled()
  })

  it('avisa si la descarga falla, pero no si la cierra la persona', async () => {
    files.downloadVoice.mockRejectedValue(new Error('sin red'))
    const { result } = setup()
    await act(() => result.current.acceptDownload())
    expect(result.current.status).toBe('download-failed')

    files.downloadVoice.mockImplementation(
      (_progress: unknown, signal: AbortSignal) =>
        new Promise((_resolve, reject) => {
          signal.addEventListener('abort', () => reject(new Error('cancelada')))
        })
    )
    act(() => void result.current.acceptDownload())
    await act(async () => result.current.closeDownload())
    expect(result.current.status).toBe('idle')
  })

  it('manda los títulos antes que el audio y entrega el texto al terminar', async () => {
    const { result } = await recording()
    act(() => speak(new Float32Array(1600)))
    act(() => result.current.finish())

    await waitFor(() => expect(FakeWorker.last.types()).toEqual(['start', 'push', 'finish']))
    expect(FakeWorker.last.sent[0]).toEqual({ type: 'start', names: ['Frieren'] })
    expect(stop).toHaveBeenCalled()
    expect(result.current.status).toBe('transcribing')

    FakeWorker.last.reply({ type: 'text', id: finishId(), text: 'Añade Frieren.' })
    expect(onText).toHaveBeenCalledWith('Añade Frieren.')
    expect(result.current.status).toBe('idle')
  })

  it('se para sola al minuto', async () => {
    const { result } = await recording()
    act(() => {
      for (let second = 0; second < MAX_SECONDS + 5; second++) speak(new Float32Array(16_000))
    })
    await waitFor(() => expect(FakeWorker.last.types()).toContain('finish'))
    expect(FakeWorker.last.types().filter((type) => type === 'push')).toHaveLength(MAX_SECONDS)
    expect(result.current.status).toBe('transcribing')
  })

  it('al cancelar apaga el micrófono e ignora el texto que llegue después', async () => {
    const { result } = await recording()
    act(() => result.current.finish())
    await waitFor(() => expect(FakeWorker.last.types()).toContain('finish'))
    act(() => result.current.cancel())
    FakeWorker.last.reply({ type: 'text', id: finishId(), text: 'tarde' })

    expect(stop).toHaveBeenCalled()
    expect(onText).not.toHaveBeenCalled()
    expect(result.current.status).toBe('idle')
  })

  it('cierra el micrófono si se concede después de cancelar', async () => {
    let allow: (recorder: { stop: () => void }) => void = () => undefined
    openMicrophone.mockReturnValue(new Promise((resolve) => (allow = resolve)))
    const { result } = setup()
    let started: Promise<void> = Promise.resolve()
    await act(async () => {
      started = result.current.start()
    })
    act(() => result.current.cancel())
    await act(async () => {
      allow({ stop })
      await started
    })
    expect(stop).toHaveBeenCalled()
    expect(result.current.status).toBe('idle')
  })

  it('explica el permiso denegado, el audio vacío y el fallo del motor', async () => {
    openMicrophone.mockRejectedValueOnce(new DOMException('no', 'NotAllowedError'))
    const { result } = setup()
    await act(() => result.current.start())
    expect(onProblem).toHaveBeenLastCalledWith(
      'Permite usar el micrófono en los ajustes del navegador.'
    )

    await act(() => result.current.start())
    act(() => result.current.finish())
    await waitFor(() => expect(FakeWorker.last.types()).toContain('finish'))
    FakeWorker.last.reply({ type: 'text', id: finishId(), text: '' })
    expect(onProblem).toHaveBeenLastCalledWith('No se ha entendido nada. Prueba otra vez.')

    await act(() => result.current.start())
    const broken = FakeWorker.last
    broken.reply({ type: 'error' })
    expect(onProblem).toHaveBeenLastCalledWith('No se pudo transcribir. Prueba otra vez.')
    expect(broken.terminate).toHaveBeenCalled()
    expect(result.current.status).toBe('idle')
  })
})
