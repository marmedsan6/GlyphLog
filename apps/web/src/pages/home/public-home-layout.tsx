import { Suspense } from 'react'
import { Link, Outlet } from 'react-router-dom'
import { PageSkeleton } from '@/components/shared/page-skeleton'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Button } from '@/components/ui/button'

const WRAP = 'mx-auto w-full max-w-[1160px] px-4 sm:px-7'

// Marco de la portada para visitantes sin cuenta: cabecera propia y una franja que
// explica qué es GlyphLog.
export function PublicHomeLayout() {
  return (
    <div className="min-h-screen bg-background">
      <header className="chrome border-b border-border">
        <div className={`${WRAP} flex h-[62px] items-center gap-3`}>
          <Link
            to="/"
            className="mr-auto font-display text-2xl font-extrabold leading-none tracking-[-0.01em] text-foreground"
          >
            GlyphLog
          </Link>
          <ThemeToggle />
          <Button asChild variant="outline">
            <Link to="/login">Entrar</Link>
          </Button>
          <Button asChild>
            <Link to="/register">Crear cuenta</Link>
          </Button>
        </div>
      </header>

      <div className="border-b border-border bg-card">
        <div
          className={`${WRAP} flex flex-wrap items-center justify-between gap-x-4 gap-y-1 py-[11px] text-sm`}
        >
          <p>
            GlyphLog es tu registro de anime, manga, videojuegos, series y películas. Crea una
            cuenta y guarda lo que veas aquí en tu biblioteca.
          </p>
          <Link
            to="/register"
            className="font-semibold text-primary underline-offset-4 hover:underline"
          >
            Crear cuenta gratis
          </Link>
        </div>
      </div>

      <main className={WRAP}>
        <Suspense fallback={<PageSkeleton />}>
          <Outlet />
        </Suspense>
      </main>
    </div>
  )
}
