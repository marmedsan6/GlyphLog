const ALLOWED_IMAGE_TYPES = ['image/jpeg', 'image/png', 'image/webp']
export const MAX_IMAGE_SIZE = 5 * 1024 * 1024

/** Solo el tipo: para las imágenes que se reducen antes de subirlas. */
export function validateImageType(file: File): string | null {
  return ALLOWED_IMAGE_TYPES.includes(file.type) ? null : 'La imagen debe ser JPG, PNG o WebP'
}

export function validateImageFile(file: File | null): string | null {
  if (!file) return null
  const wrongType = validateImageType(file)
  if (wrongType) return wrongType
  if (file.size > MAX_IMAGE_SIZE) {
    return 'La imagen no puede superar los 5MB'
  }
  return null
}
