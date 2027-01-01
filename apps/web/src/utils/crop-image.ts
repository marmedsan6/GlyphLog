import { Area } from 'react-easy-crop'
import { MAX_IMAGE_SIZE } from '@/utils/image-validation'

/**
 * Crea un objeto HTMLImageElement a partir de un URL o base64
 */
export const createImage = (url: string): Promise<HTMLImageElement> =>
  new Promise((resolve, reject) => {
    const image = new Image()
    image.addEventListener('load', () => resolve(image))
    image.addEventListener('error', (error) => reject(error))
    image.setAttribute('crossOrigin', 'anonymous') // Evitar problemas de CORS si la imagen viene de origen externo
    image.src = url
  })

/**
 * Lado mayor del recorte. Sobra para mostrarlo y evita subir los 12 MP o más de una foto
 * de móvil, que la API rechaza por encima de 4096 píxeles.
 */
export const MAX_OUTPUT_SIDE = 1600

/**
 * Recorta la imagen basándose en las coordenadas de píxeles proporcionadas por react-easy-crop.
 * Devuelve un archivo File recortado listo para ser subido al servidor.
 */
export async function getCroppedImage(
  imageSrc: string,
  pixelCrop: Area,
  fileName = 'cropped-cover.jpg'
): Promise<File> {
  const image = await createImage(imageSrc)
  const canvas = document.createElement('canvas')
  const ctx = canvas.getContext('2d')

  if (!ctx) {
    throw new Error('No se pudo obtener el contexto 2D del canvas')
  }

  // El canvas tiene el tamaño del recorte, reducido si supera el máximo (nunca ampliado)
  const scale = Math.min(1, MAX_OUTPUT_SIDE / Math.max(pixelCrop.width, pixelCrop.height))
  canvas.width = Math.max(1, Math.round(pixelCrop.width * scale))
  canvas.height = Math.max(1, Math.round(pixelCrop.height * scale))

  // Dibujar la porción recortada de la imagen original en el canvas
  ctx.drawImage(
    image,
    pixelCrop.x,
    pixelCrop.y,
    pixelCrop.width,
    pixelCrop.height,
    0,
    0,
    canvas.width,
    canvas.height
  )

  // Exportar el contenido del canvas como un archivo File
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => {
        if (!blob) {
          reject(new Error('El Canvas está vacío o falló la conversión'))
          return
        }
        const file = new File([blob], fileName, { type: 'image/jpeg' })
        resolve(file)
      },
      'image/jpeg',
      0.92
    )
  })
}

/** Lo que la API admite por lado (`MAX_DIMENSION` en `image_upload.rs`). */
const MAX_UPLOAD_SIDE = 4096

/**
 * Deja la imagen como está si la API la admite y, si no, la reduce. Un monitor ultraancho o
 * una captura larga de móvil pasan del límite, y esa persona solo quiere contar un fallo.
 */
export async function fitImage(file: File): Promise<File> {
  const url = URL.createObjectURL(file)
  try {
    const { naturalWidth: width, naturalHeight: height } = await createImage(url)
    if (file.size <= MAX_IMAGE_SIZE && Math.max(width, height) <= MAX_UPLOAD_SIDE) return file
    return await getCroppedImage(
      url,
      { x: 0, y: 0, width, height },
      file.name.replace(/\.[^.]*$/, '') + '.jpg'
    )
  } finally {
    URL.revokeObjectURL(url)
  }
}
