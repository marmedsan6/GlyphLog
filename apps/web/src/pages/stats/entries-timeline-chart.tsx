import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { UserStats } from '@/services/stats.service'
import { LineChart, Line, XAxis, YAxis, CartesianGrid, Tooltip, ResponsiveContainer, Legend } from 'recharts'
import { TrendingUp } from 'lucide-react'
import { CHART_AXIS, CHART_GRID, CHART_TOOLTIP } from './chart-theme'

export function EntriesTimelineChart({ stats }: { stats: UserStats }) {
  const data = stats.entries_by_month.map(([month, total]) => ({ month, total }))
  return (
    <Card>
      <CardHeader><CardTitle className="flex items-center gap-2"><TrendingUp className="h-5 w-5" />Entradas por Mes</CardTitle></CardHeader>
      <CardContent>
        {data.length === 0 ? (
          <div className="flex h-[300px] items-center justify-center text-muted-foreground">No hay datos disponibles</div>
        ) : (
          <ResponsiveContainer width="100%" height={300}>
            <LineChart data={data}>
              <CartesianGrid {...CHART_GRID} />
              <XAxis dataKey="month" {...CHART_AXIS} />
              <YAxis allowDecimals={false} {...CHART_AXIS} />
              <Tooltip {...CHART_TOOLTIP} />
              <Legend />
              <Line type="monotone" dataKey="total" stroke="oklch(var(--primary))" strokeWidth={2} name="Entradas" />
            </LineChart>
          </ResponsiveContainer>
        )}
      </CardContent>
    </Card>
  )
}
