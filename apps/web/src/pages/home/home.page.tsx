import { Link } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { ForYouInvite } from './for-you-invite'
import { GamesSection } from './games-section'
import { HomeActionsProvider } from './home-actions'
import { MangaSection } from './manga-section'
import { SeasonSection } from './season-section'
import { SeasonStatsSection } from './season-stats-section'

// Portada de descubrimiento. Es pública: sin sesión la enmarca PublicHomeLayout y con
// sesión AppLayout (ver HomeFrame). Cada sección carga y falla por su cuenta.
// La capa personal («Sigues viendo», «Tu ritmo» y «Para ti» con datos) llegará como
// secciones propias; de momento, con sesión esas dos últimas no se pintan.
export function HomePage() {
  const { isAuthenticated } = useAuth()

  return (
    <HomeActionsProvider>
      <SeasonSection />
      <MangaSection />
      <GamesSection />
      <SeasonStatsSection isAuthenticated={isAuthenticated} />
      {!isAuthenticated && <ForYouInvite />}
      <HomeAttribution />
    </HomeActionsProvider>
  )
}

function HomeAttribution() {
  return (
    <div className="mt-[72px] flex flex-wrap justify-between gap-2 border-t border-border pb-10 pt-5 text-[12.5px] text-muted-foreground">
      <p>Datos de anime y manga de AniList. Datos de juegos de IGDB.</p>
      <Link to="/privacy" className="underline underline-offset-2 hover:text-foreground">
        Privacidad
      </Link>
    </div>
  )
}
