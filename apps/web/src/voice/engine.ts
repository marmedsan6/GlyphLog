// TinyASR en WebAssembly: solo mueve bytes entre JavaScript y la API en C del motor
// (`include/tinyasr.h` de github.com/dkaraush/tinyasr). Sin APIs del navegador, para poder
// medirlo también desde Node.

export const SAMPLE_RATE = 16_000

const LANGUAGE = 'es'
/**
 * Cuánto pesan los títulos. Medido el 01/01/2027 con 22 frases de voz sintética: por debajo de 6
 * no cambian nada y con 10 se cuelan donde no toca («Quiero saber» → «Elden saber»).
 */
const CONTEXT_SCORE = 6
/** Medio segundo de silencio delante: sin él se pierde la primera palabra si se habla ya. */
const LEAD = new Float32Array(SAMPLE_RATE / 2)
const BEAM = 4
const GREEDY = 1
const ERROR_SIZE = 512

interface Exports {
  memory: WebAssembly.Memory
  tinyasr_alloc(size: number): number
  tinyasr_dealloc(pointer: number, size: number): void
  tinyasr_load(
    model: number,
    modelSize: number,
    vad: number,
    vadSize: number,
    error: number,
    errorSize: number
  ): number
  tinyasr_file_new(
    models: number,
    language: number,
    beam: number,
    error: number,
    errorSize: number
  ): number
  tinyasr_file_set_context(
    file: number,
    title: number,
    description: number,
    caption: number,
    score: number
  ): void
  tinyasr_file_push(file: number, samples: number, count: number): void
  tinyasr_file_finish(file: number): void
  tinyasr_file_next(file: number): number
  tinyasr_file_free(file: number): void
}

interface Word {
  text: string
  /** Va pegada a la anterior. */
  join?: boolean
}

export interface Recognition {
  /** Audio mono a 16 kHz. Reconoce lo que ya puede, para que al terminar quede poco. */
  push(samples: Float32Array): void
  finish(): string
  cancel(): void
}

export class VoiceEngine {
  private constructor(
    private readonly wasm: Exports,
    private readonly models: number
  ) {}

  static async load(
    wasm: BufferSource,
    model: Uint8Array,
    vad: Uint8Array
  ): Promise<VoiceEngine> {
    const { instance } = await WebAssembly.instantiate(wasm, {
      env: { now: () => performance.now() / 1000 },
    })
    const exports = instance.exports as unknown as Exports
    const heap = new Heap(exports)
    const models = heap.scope((put) =>
      heap.orThrow((error) =>
        exports.tinyasr_load(put(model), model.length, put(vad), vad.length, error, ERROR_SIZE)
      )
    )
    return new VoiceEngine(exports, models)
  }

  /** `names`: títulos que es probable que se digan. Caben unas 32 palabras poco comunes. */
  start(names: readonly string[]): Recognition {
    const main = this.open(BEAM, names)
    const chunks: Float32Array[] = [LEAD]
    main.push(LEAD)
    return {
      push: (samples) => {
        chunks.push(samples)
        main.push(samples)
      },
      finish: () => {
        const text = main.finish()
        if (text) return text
        // En audios cortos la búsqueda amplia puede quedarse sin texto (corregido después en
        // TinyASR); la sencilla no tiene ese fallo.
        const fallback = this.open(GREEDY, [])
        for (const chunk of chunks) fallback.push(chunk)
        return fallback.finish()
      },
      cancel: () => main.cancel(),
    }
  }

  private open(beam: number, names: readonly string[]): Recognition {
    const { wasm } = this
    const heap = new Heap(wasm)
    const file = heap.scope((put) =>
      heap.orThrow((error) =>
        wasm.tinyasr_file_new(this.models, put(text(LANGUAGE)), beam, error, ERROR_SIZE)
      )
    )
    if (names.length > 0) {
      heap.scope((put) =>
        wasm.tinyasr_file_set_context(file, 0, put(text(names.join('\n'))), 0, CONTEXT_SCORE)
      )
    }
    let transcript = ''
    const drain = () => {
      for (let next = wasm.tinyasr_file_next(file); next; next = wasm.tinyasr_file_next(file)) {
        for (const word of JSON.parse(heap.read(next)) as Word[]) {
          transcript += word.join ? word.text : ` ${word.text}`
        }
      }
    }
    return {
      push: (samples) => {
        heap.scope((put) => {
          const bytes = new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength)
          wasm.tinyasr_file_push(file, put(bytes), samples.length)
        })
        drain()
      },
      finish: () => {
        wasm.tinyasr_file_finish(file)
        drain()
        wasm.tinyasr_file_free(file)
        return transcript.trim()
      },
      cancel: () => wasm.tinyasr_file_free(file),
    }
  }
}

/** Texto terminado en cero, como lo espera C. */
function text(value: string): Uint8Array {
  return new TextEncoder().encode(`${value}\0`)
}

class Heap {
  constructor(private readonly wasm: Exports) {}

  /** La memoria puede crecer y cambiar de buffer en cualquier llamada: no se guarda. */
  private bytes(): Uint8Array {
    return new Uint8Array(this.wasm.memory.buffer)
  }

  /** Copia datos al motor y los libera al salir. */
  scope<T>(run: (put: (data: Uint8Array) => number) => T): T {
    const blocks: [pointer: number, size: number][] = []
    try {
      return run((data) => {
        const pointer = this.wasm.tinyasr_alloc(data.length)
        blocks.push([pointer, data.length])
        this.bytes().set(data, pointer)
        return pointer
      })
    } finally {
      for (const [pointer, size] of blocks) this.wasm.tinyasr_dealloc(pointer, size)
    }
  }

  read(pointer: number): string {
    const bytes = this.bytes()
    return new TextDecoder().decode(bytes.slice(pointer, bytes.indexOf(0, pointer)))
  }

  orThrow(call: (error: number) => number): number {
    return this.scope((put) => {
      const error = put(new Uint8Array(ERROR_SIZE))
      const result = call(error)
      if (!result) throw new Error(this.read(error) || 'TinyASR no ha podido arrancar')
      return result
    })
  }
}
