import { useState } from 'react'
import { useDiscoverGames } from '@/hooks/useDiscover'
import type { DiscoverGameItem, GameWindow } from '@/types/discover'
import { gameToEntry } from '@/utils/discover-entry'
import { formatCount, formatList, formatReleaseDate } from '@/utils/discover-format'
import { gameLibraryRef } from '@/utils/title-match'
import { AddToLibraryButton } from './add-to-library-button'
import { DiscoverCover } from './discover-cover'
import { useIsInLibrary } from './home-library-context'
import { SectionHeader } from './section-header'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'
import { SectionSwitch, type SwitchOption } from './section-switch'

const WINDOW_OPTIONS: SwitchOption<GameWindow>[] = [
  { value: 'month', label: 'Salen este mes' },
  { value: 'quarter', label: 'Próximos tres meses' },
]

const LIST_CLASS = 'grid gap-x-10 md:grid-cols-2'

// «4 de diciembre, PS5 y PC»; sin plataformas, solo la fecha (EC-5).
function releaseLine(game: DiscoverGameItem): string {
  const date = game.release_date ? formatReleaseDate(game.release_date) : null
  return [date, formatList(game.platforms)].filter(Boolean).join(', ')
}

export function GamesSection() {
  const [releaseWindow, setReleaseWindow] = useState<GameWindow>('month')
  const query = useDiscoverGames(releaseWindow)

  return (
    <section aria-labelledby="home-games-heading" className="mt-16">
      <SectionHeader id="home-games-heading" title="Los juegos más esperados">
        <SectionSwitch
          label="Periodo de lanzamiento"
          options={WINDOW_OPTIONS}
          value={releaseWindow}
          onChange={setReleaseWindow}
        />
      </SectionHeader>

      {query.isPending && (
        <SectionLoading label="Cargando los juegos">
          <div className={LIST_CLASS}>
            {Array.from({ length: 6 }, (_, index) => (
              <SkeletonBlock key={index} className="my-3 h-24" />
            ))}
          </div>
        </SectionLoading>
      )}
      {query.isError && <SectionError what="los juegos" onRetry={() => void query.refetch()} />}
      {query.data && query.data.items.length === 0 && (
        <p className="text-sm text-muted-foreground">
          No hay lanzamientos destacados en este periodo.
        </p>
      )}
      {query.data && query.data.items.length > 0 && (
        <ol aria-label="Juegos más esperados" className={LIST_CLASS}>
          {query.data.items.map((game, index) => (
            <GameRow key={game.id} game={game} position={index + 1} />
          ))}
        </ol>
      )}
    </section>
  )
}

function GameRow({ game, position }: { game: DiscoverGameItem; position: number }) {
  const inLibrary = useIsInLibrary(gameLibraryRef(game))

  return (
    <li className="grid grid-cols-[26px_64px_1fr_auto] items-center gap-3.5 border-t border-border py-3">
      <span
        aria-hidden="true"
        className="text-right font-display text-xl font-extrabold text-muted-foreground"
      >
        {position}
      </span>
      <DiscoverCover
        title={game.title}
        url={game.cover_url}
        className="w-16"
        ribbon={inLibrary ? 'compact' : undefined}
      />
      <div className="min-w-0">
        <p className="text-[15px] font-semibold">{game.title}</p>
        <p className="text-[13px] text-muted-foreground">{releaseLine(game)}</p>
      </div>
      <div className="text-right text-[13px]">
        <b className="block text-[15px] font-semibold">{formatCount(game.hypes)}</b>
        <span className="text-muted-foreground">lo esperan</span>
        <div className="mt-[3px]">
          <AddToLibraryButton
            entry={gameToEntry(game)}
            label="Lo quiero jugar"
            inLibrary={inLibrary}
          />
        </div>
      </div>
    </li>
  )
}
