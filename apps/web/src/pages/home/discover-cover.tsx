import { useState } from 'react'
import { cn } from '@/lib/utils'

interface DiscoverCoverProps {
  title: string
  url: string | null
  color?: string | null
  className?: string
}

// Solo se aceptan colores #rrggbb y portadas https, porque llegan de AniList/IGDB y
// acaban en un `style` y en un `src`.
const HEX_COLOR = /^#[0-9a-f]{6}$/i

function safeCoverUrl(url: string | null): string | null {
  return url && url.startsWith('https://') ? url : null
}

// Portada 2:3. Sin imagen (o si no carga) queda un recuadro con el color de la obra,
// o el del borde del tema, y el título encima.
export function DiscoverCover({ title, url, color, className }: DiscoverCoverProps) {
  const [failed, setFailed] = useState(false)
  const src = failed ? null : safeCoverUrl(url)
  const base = color && HEX_COLOR.test(color) ? color : 'oklch(var(--border))'

  return (
    <div
      className={cn(
        'relative grid aspect-[2/3] place-items-end justify-items-start overflow-hidden rounded-[3px]',
        className
      )}
      style={{ backgroundImage: `linear-gradient(165deg, ${base}, #241d18)` }}
    >
      <span
        aria-hidden="true"
        className="p-2 font-serif text-[13px] font-semibold leading-tight text-white [text-shadow:0_1px_2px_#0008]"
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
    </div>
  )
}
