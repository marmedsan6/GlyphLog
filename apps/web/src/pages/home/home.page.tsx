import { LegalLinks } from '@/components/shared/legal-page'
import { SupportLink } from '@/components/shared/support-link'
import { useAuth } from '@/hooks/useAuth'
import { useInterests } from '@/hooks/useInterests'
import { ContinuingSection } from './continuing-section'
import { ForYouInvite } from './for-you-invite'
import { ForYouSection } from './for-you-section'
import { GamesSection } from './games-section'
import { HomeActionsProvider } from './home-actions'
import { HomeLibraryProvider } from './home-library'
import { InterestsDialog } from './interests-dialog'
import { MangaSection } from './manga-section'
import { PaceChart } from './pace-chart'
import { ReleasesSection } from './releases-section'
import { CHART_CLASS } from './row-class'
import { SeasonSection } from './season-section'
import { SectionLoading, SkeletonBlock } from './section-states'
import { SeasonStatsSection } from './season-stats-section'

const FOOTER_LINK = 'underline underline-offset-2 hover:text-foreground'

// Portada de descubrimiento. Es pública: sin sesión la enmarca PublicHomeLayout y con
// sesión AppLayout (ver HomeFrame). Cada sección carga y falla por su cuenta.
// Con sesión se añade la capa personal: «Sigues viendo» y «Tu ritmo» (de /home/me),
// «Para ti» (de /home/for-you) y la franja «En tu lista». Sin sesión no se pide nada
// de /home/*, y salen los cinco tipos: elegir cuáles interesan es de cada cuenta.
export function HomePage() {
  const { isAuthenticated } = useAuth()

  return (
    <HomeActionsProvider>
      <HomeLibraryProvider isAuthenticated={isAuthenticated}>
        {isAuthenticated && <ContinuingSection action={<InterestsDialog />} />}
        <DiscoverSections isAuthenticated={isAuthenticated} />
        <HomeAttribution />
      </HomeLibraryProvider>
    </HomeActionsProvider>
  )
}

function DiscoverSections({ isAuthenticated }: { isAuthenticated: boolean }) {
  const { isOn, isLoading } = useInterests({ enabled: isAuthenticated })

  // Solo la primera vez en cada dispositivo: después el perfil ya está guardado en él.
  if (isLoading) {
    return (
      <SectionLoading label="Cargando Inicio">
        <SkeletonBlock className="mt-[38px] h-[420px]" />
      </SectionLoading>
    )
  }

  const anime = isOn('anime')
  return (
    <>
      {anime ? <SeasonSection /> : <h1 className="sr-only">Inicio</h1>}
      {isOn('series') && <ReleasesSection type="series" />}
      {isOn('movie') && <ReleasesSection type="movie" />}
      {isOn('manga') && <MangaSection />}
      {isOn('game') && <GamesSection />}
      {/* Las cifras y «Para ti» son de la temporada de anime. «Tu ritmo» es de la persona y
          se queda. */}
      {anime ? (
        <>
          <SeasonStatsSection isAuthenticated={isAuthenticated} />
          {isAuthenticated ? <ForYouSection /> : <ForYouInvite />}
        </>
      ) : (
        <section aria-label="Tu ritmo" className="mt-16 max-w-sm">
          <PaceChart className={CHART_CLASS} />
        </section>
      )}
    </>
  )
}

function HomeAttribution() {
  return (
    <div className="mt-[72px] flex flex-wrap justify-between gap-2 border-t border-border pb-10 pt-5 text-[12.5px] text-muted-foreground">
      <p>Datos de anime y manga de AniList. Datos de juegos de IGDB.</p>
      <p>
        GlyphLog usa{' '}
        <a className="underline" href="https://trakt.tv">
          Trakt
        </a>
        , pero no está avalada ni certificada por Trakt
      </p>
      <nav aria-label="Sobre GlyphLog" className="flex flex-wrap gap-3">
        <SupportLink className={FOOTER_LINK} />
        <LegalLinks className={FOOTER_LINK} />
      </nav>
    </div>
  )
}
