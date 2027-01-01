import captureUrl from './capture.worklet.ts?worker&url'
import { SAMPLE_RATE } from './engine'

export interface Recorder {
  stop(): void
}

/** Abre el micrófono. Entrega trozos de 0,1 s a 16 kHz hasta que se llama a `stop`. */
export async function openMicrophone(
  onSamples: (samples: Float32Array) => void,
  onInterrupted: () => void
): Promise<Recorder> {
  // Antes de pedir el permiso: iOS solo deja arrancar el audio dentro del toque.
  const context = new AudioContext()
  let stream: MediaStream | undefined
  const stop = () => {
    stream?.getTracks().forEach((track) => track.stop())
    void context.close().catch(() => undefined)
  }
  try {
    void context.resume()
    stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1 } })
    await context.audioWorklet.addModule(captureUrl)
    await context.resume()
    const lowpass = new BiquadFilterNode(context, {
      type: 'lowpass',
      frequency: SAMPLE_RATE / 2 - 1000,
    })
    const capture = new AudioWorkletNode(context, 'glyphlog-capture', {
      numberOfOutputs: 1,
      channelCount: 1,
      channelCountMode: 'explicit',
    })
    capture.port.onmessage = (event: MessageEvent<Float32Array>) => onSamples(event.data)
    // Sale en silencio: conectado al final para que Safari no deje de procesarlo.
    context.createMediaStreamSource(stream).connect(lowpass).connect(capture)
    capture.connect(context.destination)
    // Una llamada o quitar el micrófono cortan la pista sin avisar de otra forma.
    stream.getAudioTracks()[0]?.addEventListener('ended', onInterrupted)
    return { stop }
  } catch (error) {
    stop()
    throw error
  }
}
