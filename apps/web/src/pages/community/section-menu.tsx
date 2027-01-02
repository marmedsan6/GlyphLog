import { ChevronDown, Layers, User } from 'lucide-react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import type { ForumFilters, ForumOverview } from '@/services/forum.service'
import { FORUM_SECTIONS, SECTION_NAMES } from '@/utils/forum-sections'
import { MenuOption } from './menu-option'
import { SectionTile } from './section-mark'

interface SectionMenuProps {
  filters: ForumFilters
  overview: ForumOverview | undefined
  onChange: (next: Pick<ForumFilters, 'section' | 'mine'>) => void
}

const PLAIN_TILE = 'grid h-7 w-7 shrink-0 place-items-center rounded-[3px] bg-muted'

/** El título de la página es el desplegable: dice dónde estás y deja cambiarlo. */
export function SectionMenu({ filters: { section, mine }, overview, onChange }: SectionMenuProps) {
  const counts = new Map(overview?.sections.map((item) => [item.section, item.count]))
  const title = mine ? 'Mis publicaciones' : section ? SECTION_NAMES[section] : 'Comunidad'

  return (
    <DropdownMenu modal={false}>
      <h1 className="min-w-0">
        <DropdownMenuTrigger className="group flex min-h-11 items-center gap-2.5 rounded-[3px] text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
          <span className="min-w-0 break-words font-display text-[26px] font-extrabold leading-tight text-foreground sm:text-4xl">
            {title}
          </span>
          <span className="grid h-7 w-7 shrink-0 place-items-center rounded-[3px] bg-secondary">
            <ChevronDown
              aria-hidden="true"
              className="h-4 w-4 transition-transform group-data-[state=open]:rotate-180 motion-reduce:transition-none"
            />
          </span>
          <span className="sr-only">Elegir sección</span>
        </DropdownMenuTrigger>
      </h1>
      <DropdownMenuContent align="start" className="w-[268px]">
        <MenuOption
          selected={!mine && !section}
          onSelect={() => onChange({ section: null, mine: false })}
          count={overview?.total}
          mark={
            <span aria-hidden="true" className={PLAIN_TILE}>
              <Layers className="h-4 w-4" />
            </span>
          }
        >
          Todas las secciones
        </MenuOption>
        <MenuOption
          selected={mine}
          onSelect={() => onChange({ section: null, mine: true })}
          count={overview?.mine}
          mark={
            <span aria-hidden="true" className={PLAIN_TILE}>
              <User className="h-4 w-4" />
            </span>
          }
        >
          Mis publicaciones
        </MenuOption>
        <DropdownMenuSeparator />
        {FORUM_SECTIONS.map((item) => (
          <MenuOption
            key={item}
            selected={section === item}
            onSelect={() => onChange({ section: item, mine: false })}
            count={counts.get(item)}
            mark={<SectionTile section={item} />}
          >
            {SECTION_NAMES[item]}
          </MenuOption>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
