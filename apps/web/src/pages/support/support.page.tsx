import { LegalPage } from '@/components/shared/legal-page'
import { Button } from '@/components/ui/button'
import { getSupportProviders } from '@/lib/support'
import { NotFoundPage } from '@/pages/not-found/not-found.page'

export function SupportPage() {
  const providers = getSupportProviders()
  if (!providers.length) return <NotFoundPage />

  return (
    <LegalPage title="Apoyar GlyphLog">
      <p>
        GlyphLog es gratis. Donar es voluntario y no desbloquea ninguna función. Tu aportación ayuda
        a pagar el servidor, el dominio y la IA de GlyphAI.
      </p>
      <ul className="space-y-3">
        {providers.map(({ name, url, note }) => (
          <li key={name} className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Button asChild variant="outline">
              <a href={url} target="_blank" rel="noopener noreferrer">
                Donar en {name}
              </a>
            </Button>
            {note && <span>{note}</span>}
          </li>
        ))}
      </ul>
      <p>
        El pago se hace en la web de {providers.map(({ name }) => name).join(' o ')}. GlyphLog no
        guarda datos de la donación ni la vincula a ninguna cuenta.
      </p>
    </LegalPage>
  )
}
