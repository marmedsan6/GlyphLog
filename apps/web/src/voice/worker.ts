// Reconocer ocupa el hilo un buen rato, así que va aparte de la interfaz.
import { VoiceEngine, type Recognition } from './engine'
import { readVoiceFiles } from './files'

export type VoiceRequest =
  | { type: 'start'; names: string[] }
  | { type: 'push'; samples: Float32Array }
  | { type: 'finish'; id: number }
  | { type: 'cancel' }

export type VoiceReply = { type: 'text'; id: number; text: string } | { type: 'error' }

const reply = (message: VoiceReply) => postMessage(message)

const loading = readVoiceFiles().then(({ wasm, model, vad }) => VoiceEngine.load(wasm, model, vad))
let current: Recognition | null = null

function handle(engine: VoiceEngine, request: VoiceRequest): void {
  switch (request.type) {
    case 'start':
      current?.cancel()
      current = engine.start(request.names)
      break
    case 'push':
      current?.push(request.samples)
      break
    case 'finish': {
      const text = current?.finish() ?? ''
      current = null
      reply({ type: 'text', id: request.id, text })
      break
    }
    case 'cancel':
      current?.cancel()
      current = null
  }
}

// Mientras el motor carga, los mensajes esperan en orden a la misma promesa.
self.onmessage = (event: MessageEvent<VoiceRequest>) => {
  loading
    .then((engine) => handle(engine, event.data))
    .catch(() => {
      current = null
      reply({ type: 'error' })
    })
}
