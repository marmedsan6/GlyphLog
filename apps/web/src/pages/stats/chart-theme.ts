// Recharts recibe los colores por props, no por clases. Con var() siguen al tema activo sin
// volver a renderizar.
export const CHART_GRID = { strokeDasharray: '3 3', stroke: 'oklch(var(--border))' }

export const CHART_AXIS = {
  stroke: 'oklch(var(--muted-foreground))',
  tick: { fill: 'oklch(var(--muted-foreground))' },
}

export const CHART_TOOLTIP = {
  contentStyle: {
    backgroundColor: 'oklch(var(--popover))',
    border: '1px solid oklch(var(--border))',
    borderRadius: 'var(--radius)',
  },
  labelStyle: { color: 'oklch(var(--popover-foreground))' },
  itemStyle: { color: 'oklch(var(--popover-foreground))' },
  cursor: { fill: 'oklch(var(--muted))', stroke: 'oklch(var(--border))' },
}
