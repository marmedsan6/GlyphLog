import type { ReactNode } from 'react'
import { Link } from 'react-router-dom'
import { ThemeToggle } from '@/components/shared/theme-toggle'

export const LEGAL_CONTACT_EMAIL = 'glyphbox00@gmail.com'

const LINK = 'text-foreground underline hover:no-underline'

interface LegalPageProps {
  title: string
  updated?: string
  children: ReactNode
}

// Marco común de las páginas públicas de privacidad, condiciones y apoyo.
export function LegalPage({ title, updated, children }: LegalPageProps) {
  return (
    <div className="min-h-screen bg-background">
      <div className="fixed right-4 top-4 z-50">
        <ThemeToggle />
      </div>
      <main className="mx-auto max-w-2xl space-y-8 px-4 py-16 text-sm leading-6 text-muted-foreground">
        <header className="space-y-3">
          <p className="text-[10px] text-primary">GlyphLog</p>
          <h1 className="font-display text-3xl font-extrabold tracking-tight text-foreground">
            {title}
          </h1>
          {updated && <p>Última actualización: {updated}</p>}
          <div className="rule-double" />
        </header>
        {children}
        <nav aria-label="Enlaces legales" className="flex flex-wrap gap-4">
          <LegalLinks className={LINK} />
          <Link to="/" className={LINK}>
            Volver al inicio
          </Link>
        </nav>
      </main>
    </div>
  )
}

interface LegalSectionProps {
  title: string
  id?: string
  children: ReactNode
}

export function LegalSection({ title, id, children }: LegalSectionProps) {
  return (
    <section
      id={id}
      className="space-y-3 [&_h3]:pt-1 [&_h3]:font-semibold [&_h3]:text-foreground [&_ul]:list-disc [&_ul]:space-y-1 [&_ul]:pl-5"
    >
      <h2 className="font-display text-lg font-extrabold text-foreground">{title}</h2>
      {children}
    </section>
  )
}

export function LegalContact() {
  return (
    <a href={`mailto:${LEGAL_CONTACT_EMAIL}`} className={LINK}>
      {LEGAL_CONTACT_EMAIL}
    </a>
  )
}

export function LegalLinks({ className }: { className?: string }) {
  return (
    <>
      <Link to="/privacy" className={className}>
        Privacidad
      </Link>
      <Link to="/terms" className={className}>
        Condiciones de uso
      </Link>
    </>
  )
}
