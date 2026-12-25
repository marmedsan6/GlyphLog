import { Fragment } from 'react'
import { Link } from 'react-router-dom'
import { useHomeForYou } from '@/hooks/useHome'
import type { ForYouItem, ForYouReason } from '@/types/home'
import { animeToEntry } from '@/utils/discover-entry'
import { formatScore } from '@/utils/discover-format'
import { getGenreLabel } from '@/utils/genre-labels'
import { formatDecimal } from '@/utils/home-format'
import { animeLibraryRef } from '@/utils/title-match'
import { AddToLibraryButton } from './add-to-library-button'
import { DiscoverCover } from './discover-cover'
import { useIsInLibrary } from './home-library-context'
import { SectionHeader } from './section-header'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'

const GRID_CLASS = 'grid gap-7 md:grid-cols-3'
const MESSAGE_CLASS = 'text-[15px] text-muted-foreground'
const LINK_CLASS = 'font-semibold text-primary underline-offset-4 hover:underline'

// «Para ti» con sesión: tres series de la temporada elegidas por regla (D-2), cada
// una con su motivo, y el enlace para pedir más a GlyphAI.
export function ForYouSection() {
  const query = useHomeForYou()

  return (
    <section aria-labelledby="home-for-you-heading" className="mt-16">
      <SectionHeader id="home-for-you-heading" title="Para ti">
        <span className="ml-auto">
          <Link to="/chat" className={LINK_CLASS}>
            Pedir más a GlyphAI
          </Link>
        </span>
      </SectionHeader>

      {query.isPending && (
        <SectionLoading label="Cargando tus recomendaciones">
          <div className={GRID_CLASS}>
            {Array.from({ length: 3 }, (_, index) => (
              <SkeletonBlock key={index} className="h-[135px]" />
            ))}
          </div>
        </SectionLoading>
      )}
      {query.isError && (
        <SectionError what="tus recomendaciones" onRetry={() => void query.refetch()} />
      )}
      {query.data?.status === 'not_enough_data' && (
        <p className={MESSAGE_CLASS}>
          Puntúa al menos tres series que te gusten y aquí verás qué ver después.{' '}
          <Link to="/collection" className={LINK_CLASS}>
            Ir a tu colección
          </Link>
        </p>
      )}
      {query.data?.status === 'ok' && query.data.items.length === 0 && (
        <p className={MESSAGE_CLASS}>
          Esta temporada no hay series que encajen con tus géneros favoritos.
        </p>
      )}
      {query.data?.status === 'ok' && query.data.items.length > 0 && (
        <ul aria-label="Recomendaciones" className={GRID_CLASS}>
          {query.data.items.map((item) => (
            <ForYouCard key={item.anime.id} item={item} />
          ))}
        </ul>
      )}
    </section>
  )
}

function ForYouCard({ item }: { item: ForYouItem }) {
  const { anime, reason } = item
  const inLibrary = useIsInLibrary(animeLibraryRef(anime))

  return (
    <li className="grid grid-cols-[90px_1fr] items-start gap-3.5">
      <DiscoverCover
        title={anime.title}
        url={anime.cover_url}
        color={anime.cover_color}
        className="w-[90px]"
        ribbon={inLibrary ? 'normal' : undefined}
      />
      <div className="min-w-0">
        <h3 className="font-display text-[17px] font-extrabold leading-[1.2]">{anime.title}</h3>
        <p className="mt-1.5 text-[13px] text-muted-foreground">
          <ReasonText reason={reason} />
        </p>
        <div className="mt-2">
          <AddToLibraryButton
            entry={animeToEntry(anime)}
            label="Añadir a pendientes"
            inLibrary={inLibrary}
          />
        </div>
      </div>
    </li>
  )
}

function Strong({ children }: { children: React.ReactNode }) {
  return <b className="font-semibold text-foreground">{children}</b>
}

// «misterio», «romance y drama»: géneros traducidos, en minúscula y en negrita.
function GenreList({ genres }: { genres: string[] }) {
  return (
    <>
      {genres.map((genre, index) => (
        <Fragment key={genre}>
          {index > 0 && (index === genres.length - 1 ? ' y ' : ', ')}
          <Strong>{getGenreLabel(genre).toLowerCase()}</Strong>
        </Fragment>
      ))}
    </>
  )
}

function ReasonText({ reason }: { reason: ForYouReason }) {
  if (reason.kind === 'rated_entry') {
    return (
      <>
        Le diste un <Strong>{formatDecimal(reason.entry_rating)}</Strong> a{' '}
        <Strong>{reason.entry_title}</Strong>
        {reason.genres.length > 0 && (
          <>
            , que también es de <GenreList genres={reason.genres} />
          </>
        )}
        .
      </>
    )
  }
  return (
    <>
      Tus mejores notas son de <GenreList genres={reason.genres} />, y esta tiene un{' '}
      <Strong>{formatScore(reason.score)}</Strong> en AniList.
    </>
  )
}
