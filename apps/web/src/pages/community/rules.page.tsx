import { Link } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { BackLink } from './back-link'

// Pública, como las condiciones de las que forma parte: se puede leer antes de crear la cuenta.
export function RulesPage() {
  const { isAuthenticated } = useAuth()

  return (
    // El marco público no deja hueco arriba: la portada pone el suyo.
    <div className={isAuthenticated ? undefined : 'py-6'}>
      {isAuthenticated ? <BackLink /> : <BackLink to="/terms">Condiciones de uso</BackLink>}
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight sm:text-4xl">
          Normas de la comunidad
        </h1>
      </div>
      <div className="max-w-2xl text-[15px] leading-relaxed">
        <p>
          Valen para las publicaciones, las respuestas y los comentarios de las fichas. Forman parte
          de las{' '}
          <Link to="/terms" className="underline underline-offset-4">
            condiciones de uso
          </Link>
          .
        </p>
        <ul className="mt-4 list-disc space-y-2 pl-5">
          <li>Discute sobre las obras, no sobre las personas. Nada de insultos ni acoso.</li>
          <li>Tapa lo que destripe la historia, y no lo pongas en el título.</li>
          <li>No hagas publicidad ni repitas la misma publicación.</li>
          <li>No enlaces copias pirata.</li>
          <li>No publiques datos personales, ni tuyos ni de otra gente.</li>
        </ul>
        <h2 className="mb-2 mt-7 font-display text-lg font-extrabold">Si alguien no las cumple</h2>
        <p>
          Denúncialo desde la propia publicación, respuesta o comentario. Podemos borrarlo y
          suspender la cuenta: lo demás que haya escrito se oculta y deja de poder participar, pero
          conserva su colección. Si crees que nos hemos equivocado contigo,{' '}
          <Link to="/feedback" className="underline underline-offset-4">
            escríbenos
          </Link>
          .
        </p>
      </div>
    </div>
  )
}
