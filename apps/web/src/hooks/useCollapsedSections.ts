import { useState } from 'react'
import { readCollapsedSections, writeCollapsedSections } from '@/utils/collapsed-sections'
import type { EntryStatus } from '@/types'

// Qué secciones tiene plegadas la persona en este navegador.
export function useCollapsedSections() {
  const [collapsed, setCollapsed] = useState(readCollapsedSections)

  function toggle(status: EntryStatus): void {
    setCollapsed((current) => {
      const next = current.includes(status)
        ? current.filter((item) => item !== status)
        : [...current, status]
      writeCollapsedSections(next)
      return next
    })
  }

  return { isCollapsed: (status: EntryStatus) => collapsed.includes(status), toggle }
}
