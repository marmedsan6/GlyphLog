import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { SectionHeader } from './section-header'

// Tres tarjetas de muestra hechas solo de formas: difuminadas, ocultas al lector de
// pantalla y sin nada enfocable. No llevan datos de nadie.
function SampleCards() {
  return (
    <div
      data-testid="for-you-sample"
      aria-hidden="true"
      className="pointer-events-none grid select-none gap-7 opacity-50 blur-[6px] md:grid-cols-3"
    >
      {['#5a2a4a', '#2a4a7a', '#3a5a3a'].map((color) => (
        <div key={color} className="grid grid-cols-[90px_1fr] gap-3.5">
          <div
            className="aspect-[2/3] rounded-[3px]"
            style={{ backgroundImage: `linear-gradient(165deg, ${color}, #241d18)` }}
          />
          <div className="space-y-2 pt-1">
            <div className="h-4 w-3/4 rounded-[2px] bg-foreground/60" />
            <div className="h-3 w-full rounded-[2px] bg-muted-foreground/50" />
            <div className="h-3 w-5/6 rounded-[2px] bg-muted-foreground/50" />
            <div className="h-3 w-1/3 rounded-[2px] bg-primary/70" />
          </div>
        </div>
      ))}
    </div>
  )
}

export function ForYouInvite() {
  return (
    <section aria-labelledby="home-for-you-heading" className="mt-16">
      <SectionHeader id="home-for-you-heading" title="Para ti" />
      <div className="relative">
        <SampleCards />
        <div className="absolute inset-0 grid place-items-center text-center">
          <div>
            <p className="mx-auto mb-3.5 max-w-[400px] text-[15px]">
              Cuando tengas unas cuantas series en tu biblioteca, aquí verás qué ver, leer o jugar
              después y por qué.
            </p>
            <Button asChild>
              <Link to="/register">Crear cuenta gratis</Link>
            </Button>
          </div>
        </div>
      </div>
    </section>
  )
}
