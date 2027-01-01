// El programa más pequeño que usa instrucciones SIMD, que el motor necesita.
const SIMD_PROBE = new Uint8Array([
  0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15,
  253, 98, 11,
])

/** Si falta algo, el micrófono no se enseña: escribir sigue funcionando igual. */
export function voiceIsSupported(): boolean {
  return (
    'caches' in window &&
    'AudioWorkletNode' in window &&
    'DecompressionStream' in window &&
    typeof navigator.mediaDevices?.getUserMedia === 'function' &&
    typeof WebAssembly === 'object' &&
    WebAssembly.validate(SIMD_PROBE)
  )
}
