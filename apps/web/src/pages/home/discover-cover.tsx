import { useState } from 'react'
import { cn } from '@/lib/utils'
import { getCoverImageUrl } from '@/utils/cover-image-url'

interface DiscoverCoverProps {
  title: string
  url: string | null
  color?: string | null
  className?: string
  // Franja «En tu lista» sobre la portada; `compact` para portadas estrechas (juegos).
  ribbon?: 'normal' | 'compact'
  // Portada de una entrada del usuario («Sigues viendo»): ruta de /uploads o URL que
  // ya guardó él, como en la colección. Las demás llegan del catálogo.
  fromLibrary?: boolean
}

// Solo se aceptan colores #rrggbb y portadas del catálogo, porque llegan de fuera y acaban
// en un `style` y en un `src`. Las de Trakt las sirve nuestra API, con su ruta.
const HEX_COLOR = /^#[0-9a-f]{6}$/i
const CATALOG_IMAGES = '/api/v1/external/images/'

function safeCoverUrl(url: string | null, fromLibrary: boolean): string | null {
  if (fromLibrary || url?.startsWith(CATALOG_IMAGES)) return getCoverImageUrl(url)
  return url && url.startsWith('https://') ? url : null
}

export const IN_LIBRARY_LABEL = 'En tu lista'

// Portada 2:3. Sin imagen (o si no carga) queda un recuadro con el color de la obra,
// o el del tema, y el título encima.
export function DiscoverCover({
  title,
  url,
  color,
  className,
  ribbon,
  fromLibrary = false,
}: DiscoverCoverProps) {
  const [failed, setFailed] = useState(false)
  const src = failed ? null : safeCoverUrl(url, fromLibrary)
  const base = color && HEX_COLOR.test(color) ? color : 'oklch(var(--cover-base))'

  return (
    <div
      className={cn(
        'relative grid aspect-[2/3] place-items-end justify-items-start overflow-hidden rounded-[3px]',
        className
      )}
      style={{ backgroundImage: `linear-gradient(165deg, ${base}, oklch(var(--cover-shade)))` }}
    >
      <span
        aria-hidden="true"
        className="p-2 font-display text-[13px] font-extrabold leading-tight text-white [text-shadow:0_1px_2px_#0008]"
      >
        {title}
      </span>
      {src && (
        <img
          src={src}
          alt=""
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setFailed(true)}
          className="absolute inset-0 h-full w-full object-cover"
        />
      )}
      {ribbon && (
        <span
          className={cn(
            'absolute inset-x-0 bottom-0 z-[1] bg-primary font-semibold leading-tight text-primary-foreground',
            ribbon === 'compact'
              ? 'px-1 py-[3px] text-center text-[10.5px]'
              : 'px-2 py-[5px] text-[11.5px]'
          )}
        >
          {IN_LIBRARY_LABEL}
        </span>
      )}
    </div>
  )
}
