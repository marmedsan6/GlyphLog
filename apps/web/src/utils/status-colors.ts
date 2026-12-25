// Color de cada estado en las gráficas, a partir de los tokens comunes a los tres temas.
// Las etiquetas sobre la portada (StatusStamp) no llevan color de estado.
const STATUS_CHART_COLORS: Record<string, string> = {
  completed: 'oklch(var(--success))',
  watching: 'oklch(var(--info))',
  reading: 'oklch(var(--info))',
  playing: 'oklch(var(--info))',
  plan_to_watch: 'oklch(var(--muted-foreground))',
  plan_to_read: 'oklch(var(--muted-foreground))',
  plan_to_play: 'oklch(var(--muted-foreground))',
  on_hold: 'oklch(var(--warning))',
  dropped: 'oklch(var(--destructive))',
}

export function getStatusChartColor(status: string): string {
  return STATUS_CHART_COLORS[status] ?? 'oklch(var(--muted-foreground))'
}
