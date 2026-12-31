import { afterEach, describe, expect, it, vi } from 'vitest'
import { getCroppedImage } from './crop-image'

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
