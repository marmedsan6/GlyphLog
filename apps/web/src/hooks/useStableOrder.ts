import { useState } from 'react'

interface Identified {
  id: string
}

// Al guardar, «En curso» se reordena por actividad y la tarjeta que se acaba de tocar
// saltaría bajo el dedo. Desde el primer toque se conserva el orden (y las que se
// completen siguen en su sitio) hasta que cambien los filtros o se salga de la página.
export function useStableOrder<T extends Identified>(items: T[], resetKey: string) {
  const [frozen, setFrozen] = useState<{ key: string; items: T[] } | null>(null)
  const held = frozen?.key === resetKey ? frozen.items : null

  let ordered = items
  if (held) {
    const fresh = new Map(items.map((item) => [item.id, item]))
    const known = new Set(held.map((item) => item.id))
    ordered = [
      ...held.map((item) => fresh.get(item.id) ?? item),
      ...items.filter((item) => !known.has(item.id)),
    ]
  }

  return {
    items: ordered,
    freeze: () => setFrozen({ key: resetKey, items: ordered }),
    release: () => setFrozen(null),
  }
}
