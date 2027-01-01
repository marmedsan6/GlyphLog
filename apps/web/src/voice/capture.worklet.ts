// Corre en el hilo de audio: pasa el micrófono a mono de 16 kHz y lo manda en trozos de 0,1 s.
// El filtro que evita el ruido al bajar de frecuencia va antes, en `recorder.ts`.

// TypeScript no trae los tipos de este entorno.
declare const sampleRate: number
declare class AudioWorkletProcessor {
  readonly port: MessagePort
}
declare function registerProcessor(name: string, processor: typeof AudioWorkletProcessor): void

const TARGET_RATE = 16_000
const CHUNK = TARGET_RATE / 10

class Capture extends AudioWorkletProcessor {
  private readonly step = sampleRate / TARGET_RATE
  /** Posición de la siguiente muestra de salida; -1 es la última del bloque anterior. */
  private position = 0
  private previous = 0
  private chunk = new Float32Array(CHUNK)
  private filled = 0

  process(inputs: Float32Array[][]): boolean {
    const input = inputs[0]?.[0]
    if (!input) return true
    while (this.position <= input.length - 1) {
      const before = Math.floor(this.position)
      const a = before < 0 ? this.previous : input[before]
      const b = input[Math.min(before + 1, input.length - 1)]
      this.write(a + (b - a) * (this.position - before))
      this.position += this.step
    }
    this.position -= input.length
    this.previous = input[input.length - 1]
    return true
  }

  private write(sample: number): void {
    this.chunk[this.filled++] = sample
    if (this.filled < CHUNK) return
    this.port.postMessage(this.chunk, [this.chunk.buffer])
    this.chunk = new Float32Array(CHUNK)
    this.filled = 0
  }
}

registerProcessor('glyphlog-capture', Capture)
