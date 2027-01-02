import {
  BookOpen,
  CircleHelp,
  Clapperboard,
  Gamepad2,
  MessageSquare,
  ThumbsUp,
  type LucideIcon,
} from 'lucide-react'
import type { ForumSection } from '@/services/forum.service'
import { SECTION_NAMES, sectionInk, sectionTint } from '@/utils/forum-sections'

const ICONS: Record<ForumSection, LucideIcon> = {
  questions: CircleHelp,
  recommendations: ThumbsUp,
  anime_manga: BookOpen,
  games: Gamepad2,
  series_movies: Clapperboard,
  glyphlog: MessageSquare,
}

export function SectionName({ section }: { section: ForumSection }) {
  return (
    <span className="font-medium" style={{ color: sectionInk(section) }}>
      {SECTION_NAMES[section]}
    </span>
  )
}

export function SectionTile({ section }: { section: ForumSection }) {
  const Icon = ICONS[section]
  return (
    <span
      aria-hidden="true"
      className="grid h-7 w-7 shrink-0 place-items-center rounded-[3px]"
      style={{ color: sectionInk(section), backgroundColor: sectionTint(section) }}
    >
      <Icon className="h-4 w-4" />
    </span>
  )
}
