import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { UserStats } from '@/services/stats.service'
import { BookOpen, Film, Gamepad2, Tv, Clapperboard, Star, CheckCircle2 } from 'lucide-react'

interface StatsOverviewProps {
  stats: UserStats
}

export function StatsOverview({ stats }: StatsOverviewProps) {
  const cards = [
    ['Total de Entradas', stats.total_entries, BookOpen, 'text-info', 'bg-info/15'],
    ['Anime', stats.by_type.anime || 0, Film, 'text-chart-anime', 'bg-chart-anime/15'],
    ['Manga', stats.by_type.manga || 0, BookOpen, 'text-chart-manga', 'bg-chart-manga/15'],
    ['Juegos', stats.by_type.game || 0, Gamepad2, 'text-chart-game', 'bg-chart-game/15'],
    ['Series', stats.by_type.series || 0, Tv, 'text-chart-series', 'bg-chart-series/15'],
    ['Películas', stats.by_type.movie || 0, Clapperboard, 'text-chart-movie', 'bg-chart-movie/15'],
    ['Rating Promedio', stats.avg_rating.toFixed(1), Star, 'text-warning', 'bg-warning/15'],
    ['Completados', stats.by_status.completed || 0, CheckCircle2, 'text-success', 'bg-success/15'],
  ] as const

  return (
    <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-4">
      {cards.map(([title, value, Icon, color, bgColor]) => (
        <Card key={title}>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle className="font-sans text-sm font-medium">{title}</CardTitle>
            <div className={`rounded-full p-2 ${bgColor}`}>
              <Icon className={`h-4 w-4 ${color}`} />
            </div>
          </CardHeader>
          <CardContent>
            <div className="text-2xl font-bold">{value}</div>
          </CardContent>
        </Card>
      ))}
    </div>
  )
}
