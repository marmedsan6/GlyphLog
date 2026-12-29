import type { SelectedEntry } from '@/hooks/useBulkActions'

export interface Selection {
  selecting: boolean
  isSelected: (id: string) => boolean
  toggle: (entry: SelectedEntry) => void
}
