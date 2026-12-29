import { ImageOff } from 'lucide-react'
import { cn } from '@/lib/utils'
import { getCoverImageUrl } from '@/utils/cover-image-url'

interface EntryCoverProps {
  coverImage: string | null
  // Vacío cuando el título ya está escrito al lado.
  alt?: string
  className?: string
}

export function EntryCover({ coverImage, alt = '', className }: EntryCoverProps) {
  const url = getCoverImageUrl(coverImage)

  return (
    <span
      className={cn(
        'relative block aspect-[2/3] shrink-0 overflow-hidden rounded-[3px] bg-gradient-to-br from-cover-base to-cover-shade',
        className
      )}
    >
      {url ? (
        <img
          src={url}
          alt={alt}
          loading="lazy"
          decoding="async"
          className="absolute inset-0 h-full w-full object-cover"
        />
      ) : (
        <span className="absolute inset-0 flex items-center justify-center text-white">
          <ImageOff className="h-5 w-5" aria-hidden="true" />
          <span className="sr-only">{alt || 'Sin imagen'}</span>
        </span>
      )}
    </span>
  )
}
