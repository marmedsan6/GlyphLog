import { useCallback, useEffect, useRef } from 'react'
import { useLocation, useNavigate, useSearchParams } from 'react-router-dom'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { FavoriteButton } from '@/components/shared/library/favorite-button'
import { TypeTag } from '@/components/shared/library/type-tag'
import { ProgressTimeline } from '@/components/shared/progress-timeline'
import { Tabs } from '@/components/shared/tabs'
import { useComments } from '@/hooks/useComments'
import { useEntryDetails } from '@/hooks/useEntryDetails'
import { useMediaQuery } from '@/hooks/useMediaQuery'
import type { EntrySaver } from '@/lib/entry-saver'
import { getStatusLabel, getTypeLabel } from '@/utils/entry-labels'
import type { EntryResponse } from '@/types'
import { AddToList } from './add-to-list'
import { CatalogNotice } from './catalog-notice'
import { CommentsTab } from './comments-tab'
import { DataTab } from './data-tab'
import { DEFAULT_TAB, getEntryTabs, type EntryTab } from './entry-tabs'
import { EpisodesTab } from './episodes-tab'
import { PlaytimeTab } from './playtime-tab'
import { RelatedTab } from './related-tab'
import { SummaryTab } from './summary-tab'
import { TotalOffer } from './total-offer'
import { TrackingPanel } from './tracking-panel'
import { NextStepButton } from './tracking-progress'

export interface EntryDetailViewProps {
  entry: EntryResponse
  saver: EntrySaver
}

export function EntryDetailView({ entry: original, saver }: EntryDetailViewProps) {
  const navigate = useNavigate()
  const location = useLocation()
  const [params, setParams] = useSearchParams()
  const wide = useMediaQuery('(min-width: 768px)')
  const query = useEntryDetails(original.id)
  const { data: details, isLoading } = query
  const comments = useComments(original)

  const episodes = details?.episodes
  const entry =
    original.type === 'series' && episodes?.seasons?.length
      ? {
          ...original,
          seasons: episodes.seasons,
          progress_total: episodes.total ?? original.progress_total,
        }
      : original

  // El aviso de «¿Qué nota le pones?» trae aquí; en el móvil la nota está en su pestaña.
  const toRating = !wide && location.hash === '#nota'
  const requested = toRating ? 'seguimiento' : params.get('tab')
  const { tabs, active } = getEntryTabs({
    entry,
    details,
    loading: isLoading,
    wide,
    requested,
    commentCount: comments.data?.pages[0].total,
  })

  // El aviso puede pulsarse más tarde: conserva la pestaña que esté abierta entonces.
  const searchRef = useRef(location.search)
  useEffect(() => {
    searchRef.current = location.search
  }, [location.search])
  const entryId = entry.id
  const onRate = useCallback(
    () => navigate({ pathname: `/entries/${entryId}`, search: searchRef.current, hash: 'nota' }),
    [navigate, entryId]
  )

  function handleTab(tab: EntryTab) {
    // Sin apilar pestañas en el historial: «Atrás» vuelve a la biblioteca.
    setParams(tab === DEFAULT_TAB ? {} : { tab }, { replace: true, preventScrollReset: true })
  }

  const offer = <TotalOffer entry={entry} details={details} saver={saver} />
  const tracking = (
    <TrackingPanel entry={entry} saver={saver} onRate={onRate} showNext={wide} offer={offer} />
  )
  // Lo pedido en la dirección puede depender de un catálogo que aún no ha respondido.
  const waiting = <CatalogNotice entry={entry} saver={saver} query={query} />
  const panels: Record<EntryTab, () => React.ReactNode> = {
    resumen: () => (
      <div className="space-y-6">
        {waiting}
        <SummaryTab entry={entry} details={details} />
      </div>
    ),
    seguimiento: () => tracking,
    episodios: () => <EpisodesTab entry={entry} details={details} saver={saver} onRate={onRate} />,
    duracion: () =>
      details?.playtime ? <PlaytimeTab entry={entry} playtime={details.playtime} /> : waiting,
    datos: () => <DataTab entry={entry} details={details} />,
    relacionado: () => (details?.related ? <RelatedTab related={details.related} /> : waiting),
    historial: () => (
      <ProgressTimeline seasons={entry.seasons} entryId={entry.id} hasHistory={entry.has_history} />
    ),
    comentarios: () => <CommentsTab entry={entry} query={comments} />,
  }

  return (
    <div className="grid items-start gap-4 md:grid-cols-[300px_minmax(0,1fr)] lg:gap-6">
      <div className="min-w-0 space-y-3">
        <div className="grid grid-cols-[92px_minmax(0,1fr)] items-end gap-3">
          <EntryCover coverImage={entry.cover_image} alt={`Portada de ${entry.title}`} />
          <div className="min-w-0 space-y-1.5">
            <TypeTag type={entry.type} />
            <h1 className="break-words font-display text-[22px] font-extrabold leading-tight text-foreground">
              {entry.title}
            </h1>
            <p className="text-sm text-muted-foreground">
              {getTypeLabel(entry.type)} · {getStatusLabel(entry.type, entry.status)}
              {entry.year != null && ` · ${entry.year}`}
            </p>
          </div>
        </div>
        {/* Debajo del título: detrás del seguimiento quedaban fuera de la pantalla en un portátil. */}
        <FavoriteButton entry={entry} variant="full" />
        <AddToList entryId={entry.id} />
        {wide ? tracking : <NextStepButton entry={entry} saver={saver} onRate={onRate} />}
      </div>

      <Tabs label="Secciones de la ficha" tabs={tabs} active={active} onChange={handleTab}>
        {panels[active]()}
      </Tabs>
    </div>
  )
}
