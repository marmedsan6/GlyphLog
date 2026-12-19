import { useState } from 'react'
import { useDiscoverManga } from '@/hooks/useDiscover'
import type { MangaList } from '@/types/discover'
import { mangaToEntry } from '@/utils/discover-entry'
import { getGenreLabel } from '@/utils/genre-labels'
import { mangaLibraryRef } from '@/utils/title-match'
import { DiscoverItem } from './discover-item'
import { SectionHeader } from './section-header'
import { ExternalLink, SectionError, SectionLoading, SkeletonBlock } from './section-states'
import { SectionSwitch, type SwitchOption } from './section-switch'

const LIST_OPTIONS: SwitchOption<MangaList>[] = [
  { value: 'trending', label: 'En tendencia' },
  { value: 'new', label: 'Recién empezados' },
]

const ROW_CLASS =
  'grid auto-cols-[150px] grid-flow-col gap-[18px] overflow-x-auto pb-2.5 [scrollbar-width:thin]'

export function MangaSection() {
  const [list, setList] = useState<MangaList>('trending')
  const query = useDiscoverManga(list)

  return (
    <section aria-labelledby="home-manga-heading" className="mt-16">
      <SectionHeader id="home-manga-heading" title="Lo que más se lee">
        <SectionSwitch
          label="Lista de manga"
          options={LIST_OPTIONS}
          value={list}
          onChange={setList}
        />
        <span className="ml-auto">
          <ExternalLink href="https://anilist.co/search/manga/trending">Ver más manga</ExternalLink>
        </span>
      </SectionHeader>

      {query.isPending && (
        <SectionLoading label="Cargando el manga">
          <div className={ROW_CLASS}>
            {Array.from({ length: 7 }, (_, index) => (
              <SkeletonBlock key={index} className="aspect-[2/3]" />
            ))}
          </div>
        </SectionLoading>
      )}
      {query.isError && <SectionError what="el manga" onRetry={() => void query.refetch()} />}
      {query.data && query.data.items.length === 0 && (
        <p className="text-sm text-muted-foreground">No hay manga en esta lista ahora mismo.</p>
      )}
      {query.data && query.data.items.length > 0 && (
        <ul aria-label="Manga" className={ROW_CLASS}>
          {query.data.items.map((item) => (
            <li key={item.id}>
              <DiscoverItem
                title={item.title}
                coverUrl={item.cover_url}
                coverColor={item.cover_color}
                score={item.score}
                detail={item.genres.slice(0, 2).map(getGenreLabel).join(', ')}
                entry={mangaToEntry(item)}
                libraryRef={mangaLibraryRef(item)}
                addLabel="Quiero leerlo"
              />
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
