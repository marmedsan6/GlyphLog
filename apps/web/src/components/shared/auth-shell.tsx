import type { ReactNode } from 'react'
import { Link } from 'react-router-dom'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Card, CardContent, CardHeader } from '@/components/ui/card'

interface AuthShellProps {
  title: string
  status?: string
  children: ReactNode
}

/** Marco de las pantallas de cuenta que se abren sin sesión. */
export function AuthShell({ title, status, children }: AuthShellProps) {
  return (
    <main className="flex min-h-screen flex-col bg-background">
      <header className="flex items-center justify-between px-6 py-4 sm:px-10">
        <Link to="/" className="font-display text-2xl font-extrabold leading-none text-foreground">
          GlyphLog
        </Link>
        <ThemeToggle />
      </header>
      <div className="flex flex-1 items-center justify-center px-4 pb-16">
        <Card className="w-full max-w-sm border-border/90 shadow-card">
          <CardHeader className="items-center text-center">
            <h1 className="font-display text-3xl font-extrabold leading-tight tracking-tight">
              {title}
            </h1>
            {status && (
              <p role="status" className="text-sm text-muted-foreground">
                {status}
              </p>
            )}
          </CardHeader>
          <CardContent>{children}</CardContent>
        </Card>
      </div>
    </main>
  )
}
