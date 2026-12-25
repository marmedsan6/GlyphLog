import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { UserStats } from '@/services/stats.service'
import { BarChart, Bar, XAxis, YAxis, CartesianGrid, Tooltip, ResponsiveContainer } from 'recharts'
import { Star } from 'lucide-react'
import { CHART_AXIS, CHART_GRID, CHART_TOOLTIP } from './chart-theme'

export function RatingDistributionChart({ stats }: { stats: UserStats }) {
  const data = Object.entries(stats.rating_distribution).map(([rating, count]) => ({ rating, count }))
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><Star className="h-5 w-5" />Distribución de Ratings</CardTitle></CardHeader>
      <CardContent>
        {data.length === 0 ? (
          <div className="flex h-[300px] items-center justify-center text-muted-foreground">No hay datos disponibles</div>
        ) : (
          <ResponsiveContainer width="100%" height={300}>
            <BarChart data={data}>
              <CartesianGrid {...CHART_GRID} />
              <XAxis dataKey="rating" {...CHART_AXIS} />
              <YAxis allowDecimals={false} {...CHART_AXIS} />
              <Tooltip {...CHART_TOOLTIP} />
              <Bar dataKey="count" fill="oklch(var(--primary))" radius={[8, 8, 0, 0]} />
            </BarChart>
          </ResponsiveContainer>
        )}
      </CardContent>
    </Card>
  )
}
