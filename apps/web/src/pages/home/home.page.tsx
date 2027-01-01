import { LegalLinks } from '@/components/shared/legal-page'
import { SupportLink } from '@/components/shared/support-link'
import { useAuth } from '@/hooks/useAuth'
import { ContinuingSection } from './continuing-section'
import { ForYouInvite } from './for-you-invite'
import { ForYouSection } from './for-you-section'
import { GamesSection } from './games-section'
import { HomeActionsProvider } from './home-actions'
import { HomeLibraryProvider } from './home-library'
import { MangaSection } from './manga-section'
import { SeasonSection } from './season-section'
import { SeasonStatsSection } from './season-stats-section'

const FOOTER_LINK = 'underline underline-offset-2 hover:text-foreground'

// Portada de descubrimiento. Es pública: sin sesión la enmarca PublicHomeLayout y con
// sesión AppLayout (ver HomeFrame). Cada sección carga y falla por su cuenta.
// Con sesión se añade la capa personal: «Sigues viendo» y «Tu ritmo» (de /home/me),
// «Para ti» (de /home/for-you) y la franja «En tu lista». Sin sesión no se pide nada
// de /home/*.
export function HomePage() {
  const { isAuthenticated } = useAuth()

  return (
    <HomeActionsProvider>
      <HomeLibraryProvider isAuthenticated={isAuthenticated}>
        {isAuthenticated && <ContinuingSection />}
        <SeasonSection />
        <MangaSection />
        <GamesSection />
        <SeasonStatsSection isAuthenticated={isAuthenticated} />
        {isAuthenticated ? <ForYouSection /> : <ForYouInvite />}
        <HomeAttribution />
      </HomeLibraryProvider>
    </HomeActionsProvider>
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
