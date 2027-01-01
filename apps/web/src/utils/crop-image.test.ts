import { afterEach, describe, expect, it, vi } from 'vitest'
import { fitImage, getCroppedImage } from './crop-image'

class LoadedImage {
  private onLoad: () => void = () => {}
  addEventListener(event: string, listener: () => void) {
    if (event === 'load') this.onLoad = listener
  }
  setAttribute() {}
  set src(_: string) {
    queueMicrotask(this.onLoad)
  }
}

async function crop(width: number, height: number) {
  const drawImage = vi.fn()
  const canvas = {
    width: 0,
    height: 0,
    getContext: () => ({ drawImage }),
    toBlob: (callback: (blob: Blob) => void) => callback(new Blob(['x'])),
  }
  vi.stubGlobal('Image', LoadedImage)
  vi.spyOn(document, 'createElement').mockReturnValue(canvas as unknown as HTMLElement)
  await getCroppedImage('blob:foto', { x: 10, y: 20, width, height })
  return { canvas, drawImage }
}

describe('fitImage', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  async function fit(width: number, height: number) {
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ drawImage: vi.fn() }),
      toBlob: (callback: (blob: Blob) => void) => callback(new Blob(['x'])),
    }
    class SizedImage extends LoadedImage {
      naturalWidth = width
      naturalHeight = height
    }
    vi.stubGlobal('Image', SizedImage)
    vi.stubGlobal('URL', { createObjectURL: () => 'blob:captura', revokeObjectURL: vi.fn() })
    vi.spyOn(document, 'createElement').mockReturnValue(canvas as unknown as HTMLElement)
    const original = new File(['x'], 'mi.captura.png', { type: 'image/png' })
    return { original, canvas, result: await fitImage(original) }
  }

  it('reduce la captura de un monitor más ancho de lo que admite la API', async () => {
    const { canvas, result } = await fit(5120, 1440)

    expect([canvas.width, canvas.height]).toEqual([1600, 450])
    expect([result.name, result.type]).toEqual(['mi.captura.jpg', 'image/jpeg'])
  })

  it('no toca una captura que ya cabe', async () => {
    const { original, result } = await fit(1920, 1080)

    expect(result).toBe(original)
  })
})

describe('getCroppedImage', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  it('reduce el recorte de una foto de móvil sin deformarlo', async () => {
    const { canvas, drawImage } = await crop(3024, 4032)

    expect([canvas.width, canvas.height]).toEqual([1200, 1600])
    // Se lee el recorte entero y se pinta al tamaño reducido.
    expect(drawImage).toHaveBeenCalledWith(expect.anything(), 10, 20, 3024, 4032, 0, 0, 1200, 1600)
  })

  it('no amplía un recorte pequeño', async () => {
    const { canvas } = await crop(300, 400)

    expect([canvas.width, canvas.height]).toEqual([300, 400])
  })
})
