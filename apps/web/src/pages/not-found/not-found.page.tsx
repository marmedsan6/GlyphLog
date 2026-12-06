import { Link } from 'react-router-dom'

export function NotFoundPage() {
  return (
    <div className="flex min-h-screen items-center justify-center bg-background">
      <div className="space-y-4 px-4 text-center">
        <p className="font-serif text-8xl font-semibold text-muted-foreground/25">404</p>
        <h1 className="font-serif text-2xl font-semibold text-foreground">Página no encontrada</h1>
        <p className="text-sm text-muted-foreground">
          Parece que esta ficha se traspapeló. La ruta que buscas no existe.
        </p>
        <Link to="/" className="inline-block text-sm text-foreground underline hover:no-underline">
          Volver al inicio
        </Link>
      </div>
    </div>
  )
}
