import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import type { UserStats } from "@/services/stats.service";
import { BarChart, Bar, XAxis, YAxis, CartesianGrid, Tooltip, ResponsiveContainer } from "recharts";
import { Film } from "lucide-react";
import { CHART_AXIS, CHART_GRID, CHART_TOOLTIP } from "./chart-theme";

interface StatsByTypeChartProps {
  stats: UserStats;
}

export function StatsByTypeChart({ stats }: StatsByTypeChartProps) {
  const data = [
    {
      name: "Anime",
      count: stats.by_type.anime || 0,
      fill: "oklch(var(--chart-anime))",
    },
    {
      name: "Manga",
      count: stats.by_type.manga || 0,
      fill: "oklch(var(--chart-manga))",
    },
    {
      name: "Juegos",
      count: stats.by_type.game || 0,
      fill: "oklch(var(--chart-game))",
    },
    { name: "Series", count: stats.by_type.series || 0, fill: "oklch(var(--chart-series))" },
    { name: "Películas", count: stats.by_type.movie || 0, fill: "oklch(var(--chart-movie))" },
  ];

  const hasData = data.some((item) => item.count > 0);

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Film className="h-5 w-5" />
          Distribución por Tipo
        </CardTitle>
      </CardHeader>
      <CardContent>
        {!hasData ? (
          <div className="flex h-[300px] items-center justify-center text-muted-foreground">
            No hay datos disponibles
          </div>
        ) : (
          <ResponsiveContainer width="100%" height={300}>
            <BarChart data={data}>
              <CartesianGrid {...CHART_GRID} />
              <XAxis
                dataKey="name"
                className="text-sm"
                {...CHART_AXIS}
              />
              <YAxis
                className="text-sm"
                {...CHART_AXIS}
              />
              <Tooltip {...CHART_TOOLTIP} />
              <Bar dataKey="count" radius={[8, 8, 0, 0]} />
            </BarChart>
          </ResponsiveContainer>
        )}
      </CardContent>
    </Card>
  );
}
