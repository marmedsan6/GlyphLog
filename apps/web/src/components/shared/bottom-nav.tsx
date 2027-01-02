import { NavLink } from 'react-router-dom'
import { Bot, House, Library, Plus, User, Users } from 'lucide-react'
import { cn } from '@/lib/utils'

// Barra inferior de navegación para pantallas estrechas (RF-1 de
// SPEC-app-movil.md). Hasta ahora, en el móvil, llegar a la biblioteca eran dos
// toques: abrir el cajón y elegir. Con seis destinos a un toque de pulgar, el
// cajón queda para las opciones de la cuenta.
//
// Medidas: cada destino mide 44 px de alto como mínimo y el contenedor respeta
// el área segura del iPhone con `env(safe-area-inset-bottom)`.
const ITEMS = [
  { to: '/', label: 'Inicio', icon: House, end: true },
  { to: '/collection', label: 'Colección', icon: Library, end: false },
  { to: '/entries/new', label: 'Añadir', icon: Plus, end: false },
  { to: '/community', label: 'Comunidad', icon: Users, end: false },
  { to: '/chat', label: 'GlyphAI', icon: Bot, end: false },
  { to: '/profile', label: 'Perfil', icon: User, end: false },
]

export function BottomNav() {
  return (
    <nav
      aria-label="Navegación inferior"
      className="fixed inset-x-0 bottom-0 z-40 border-t border-border bg-background/95 pb-[env(safe-area-inset-bottom)] backdrop-blur-md lg:hidden"
    >
      <ul className="mx-auto flex max-w-md items-stretch">
        {ITEMS.map((item) => (
          <li key={item.to} className="flex-1">
            <NavLink
              to={item.to}
              end={item.end}
              className={({ isActive }) =>
                cn(
                  'flex min-h-11 flex-col items-center justify-center gap-0.5 px-0.5 py-2 text-[10px] transition-colors',
                  isActive ? 'text-foreground' : 'text-muted-foreground'
                )
              }
            >
              {({ isActive }) => (
                <>
                  <item.icon
                    aria-hidden="true"
                    className={cn('h-5 w-5', isActive && 'text-primary')}
                  />
                  <span className={cn(isActive && 'font-medium')}>{item.label}</span>
                </>
              )}
            </NavLink>
          </li>
        ))}
      </ul>
    </nav>
  )
}
