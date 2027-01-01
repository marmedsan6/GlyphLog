// Los ficheros de las notas de voz: 35 MB que se descargan una vez, cuando la persona acepta, y
// se quedan en el dispositivo. Los baja al servidor `scripts/fetch-voice-model.mjs`.

const VOICE_VERSION = 'c2e03f2'
const CACHE_PREFIX = 'glyphlog-voz-'
const CACHE = CACHE_PREFIX + VOICE_VERSION

const url = (name: string) => `/voz/${VOICE_VERSION}/${name}`
const WASM = url('tinyasr.wasm')
const MODEL = url('en-es-it-pt.tzf.gz')
const VAD = url('silero_vad.onnx.gz')
const FILES = [MODEL, VAD, WASM]

/** Lo que pesan los tres juntos, para la barra de progreso. */
const TOTAL_BYTES = 35_024_679

export async function voiceIsDownloaded(): Promise<boolean> {
  const cache = await caches.open(CACHE)
  const saved = await Promise.all(FILES.map((file) => cache.match(file)))
  return saved.every(Boolean)
}

/** Descarga lo que falte. `onProgress` recibe de 0 a 1. */
export async function downloadVoice(
  onProgress: (fraction: number) => void,
  signal: AbortSignal
): Promise<void> {
  const cache = await caches.open(CACHE)
  let received = 0
  for (const file of FILES) {
    const saved = await cache.match(file)
    if (saved) {
      received += (await saved.blob()).size
      continue
    }
    const response = await fetch(file, { signal })
    if (!response.ok || !response.body) throw new Error(`${file}: HTTP ${response.status}`)
    const counted = response.body.pipeThrough(
      new TransformStream<Uint8Array, Uint8Array>({
        transform(chunk, controller) {
          received += chunk.length
          onProgress(Math.min(received / TOTAL_BYTES, 1))
          controller.enqueue(chunk)
        },
      })
    )
    // `put` solo guarda la respuesta si llega entera.
    await cache.put(file, new Response(counted, { headers: response.headers }))
  }
  const names = await caches.keys()
  await Promise.all(
    names
      .filter((key) => key.startsWith(CACHE_PREFIX) && key !== CACHE)
      .map((key) => caches.delete(key))
  )
}

export async function readVoiceFiles() {
  const cache = await caches.open(CACHE)
  const read = async (file: string) => {
    const response = await cache.match(file)
    if (!response) throw new Error('Faltan los ficheros de voz')
    return new Uint8Array(await response.arrayBuffer())
  }
  const [wasm, model, vad] = await Promise.all([
    read(WASM),
    read(MODEL).then(gunzip),
    read(VAD).then(gunzip),
  ])
  return { wasm, model, vad }
}

/** El servidor de desarrollo ya los entrega descomprimidos; nginx, tal cual. */
async function gunzip(data: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  if (data[0] !== 0x1f || data[1] !== 0x8b) return data
  const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream('gzip'))
  return new Uint8Array(await new Response(stream).arrayBuffer())
}
