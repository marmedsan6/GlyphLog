import { useEffect } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { Bot, Library, TrendingUp } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { useAuth } from '@/hooks/useAuth'
import { ThemeToggle } from '@/components/shared/theme-toggle'

// Página de inicio pública.
// Si el usuario ya está autenticado, redirige directamente a /collection.
const FEATURES = [
  {
    icon: Library,
    title: 'Tu colección, archivada',
    description: 'Guarda animes, mangas y videojuegos con portada, estado y notas en fichas de catálogo.',
  },
  {
    icon: TrendingUp,
    title: 'Progreso a la vista',
    description: 'Episodios, capítulos u horas registrados con un vistazo, y estadísticas de tu consumo.',
  },
  {
    icon: Bot,
    title: 'GlyphAI te asesora',
    description: 'Un asistente que conoce tu biblioteca y te recomienda qué ver, leer o jugar a continuación.',
  },
]

export function HomePage() {
  const { isAuthenticated } = useAuth()
  const navigate = useNavigate()

  useEffect(() => {
    if (isAuthenticated) {
      navigate('/collection', { replace: true })
    }
  }, [isAuthenticated, navigate])

  return (
    <div className="flex min-h-screen flex-col bg-background">
      <header className="flex items-center justify-between px-6 py-4 sm:px-10">
        <span className="font-serif text-2xl leading-none text-foreground">GlyphLog</span>
        <div className="flex items-center gap-2">
          <Button asChild variant="ghost" size="sm" className="hidden sm:inline-flex">
            <Link to="/login">Iniciar sesión</Link>
          </Button>
          <ThemeToggle />
        </div>
      </header>

      <main className="flex flex-1 flex-col items-center px-4 pb-20 pt-14 sm:pt-20">
        <div className="w-full max-w-3xl text-center">
          <p className="font-mono text-xs uppercase tracking-[0.32em] text-primary">
            Tu biblioteca personal
          </p>
          <h1 className="mt-4 font-serif text-6xl font-semibold leading-none tracking-tight text-foreground sm:text-7xl">
            GlyphLog
          </h1>
          <p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted-foreground">
            Registra, organiza y sigue tu colección de anime, manga y videojuegos. Una biblioteca
            ordenada solo con lo que de verdad te gusta.
          </p>
          <div className="mt-9 flex flex-col items-center justify-center gap-3 sm:flex-row">
            <Button asChild size="lg" className="w-full sm:w-auto">
              <Link to="/login">Iniciar sesión</Link>
            </Button>
            <Button asChild variant="outline" size="lg" className="w-full sm:w-auto">
              <Link to="/register">Registrarse</Link>
            </Button>
          </div>
        </div>

        <div className="mt-16 grid w-full max-w-4xl gap-4 sm:grid-cols-3">
          {FEATURES.map((feature) => (
            <Card key={feature.title} className="border-border/80">
              <CardContent className="space-y-3 p-5">
                <div className="flex h-10 w-10 items-center justify-center rounded-[3px] border border-border bg-muted/60 text-primary">
                  <feature.icon className="h-5 w-5" />
                </div>
                <h2 className="font-serif text-lg font-semibold leading-snug text-foreground">
                  {feature.title}
                </h2>
                <p className="text-sm leading-relaxed text-muted-foreground">
                  {feature.description}
                </p>
              </CardContent>
            </Card>
          ))}
        </div>
      </main>

      <footer className="border-t border-border px-6 py-4">
        <p className="text-center text-xs text-muted-foreground">
          <Link to="/privacy" className="underline underline-offset-2 hover:text-foreground">
            Privacidad
          </Link>
        </p>
      </footer>
    </div>
  )
}
