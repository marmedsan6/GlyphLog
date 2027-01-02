import { Suspense, useRef, useState } from 'react'
import { Link, NavLink, Outlet, useLocation, useNavigate } from 'react-router-dom'
import {
  Bot,
  ChevronDown,
  House,
  Inbox,
  Library,
  List,
  LogOut,
  Menu,
  MessageSquare,
  Plus,
  User,
  Users,
} from 'lucide-react'
import { BottomNav } from '@/components/shared/bottom-nav'
import { ChatWidget } from '@/components/shared/chat/chat-widget'
import { ConnectionBanner } from '@/components/shared/connection-banner'
import { PageSkeleton } from '@/components/shared/page-skeleton'
import { ProfileAvatar } from '@/components/shared/profile-avatar'
import { SearchBar } from '@/components/shared/search-bar'
import { ThemeToggle } from '@/components/shared/theme-toggle'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent } from '@/components/ui/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { useAuth } from '@/hooks/useAuth'
import { useProfile } from '@/hooks/useProfile'
import { env } from '@/lib/env'
import { cn } from '@/lib/utils'
import { originState } from '@/utils/feedback'

// Layout principal para las páginas protegidas.
// Sidebar fija en escritorio (look estantería) + topbar slim con búsqueda global.
// En móvil, la navegación vive en un cajón lateral (Dialog).
const NAV_ITEMS = [
  { to: '/', label: 'Inicio', icon: House },
  { to: '/collection', label: 'Colección', icon: Library },
  { to: '/lists', label: 'Mis listas', icon: List },
  { to: '/community', label: 'Comunidad', icon: Users },
  { to: '/chat', label: 'GlyphAI', icon: Bot },
]

interface SidebarContentProps {
  onNavigate?: () => void
}

function SidebarContent({ onNavigate }: SidebarContentProps) {
  const { logout } = useAuth()
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const { data: profile } = useProfile()

  function handleLogout(): void {
    logout()
    navigate('/login', { replace: true })
  }

  // El cajón móvil se cierra cuando el menú ya no está. Si se desmontaran a la vez, Radix
  // dejaría la página sin responder a los toques.
  const leaving = useRef(false)

  function openFromMenu(path: string, state?: unknown): void {
    leaving.current = true
    navigate(path, { state })
  }

  function closeDrawer(): void {
    if (leaving.current) onNavigate?.()
    leaving.current = false
  }

  const displayName = profile?.username || profile?.email || 'Usuario'
  const avatarUrl = profile?.avatar_url ?? null

  const navLinkClass = ({ isActive }: { isActive: boolean }) =>
    cn(
      'flex items-center gap-3 rounded-[3px] px-3 py-2 text-sm font-medium transition-colors',
      isActive
        ? 'bg-accent text-foreground shadow-[inset_2px_0_0_oklch(var(--primary))]'
        : 'text-muted-foreground hover:bg-accent/60 hover:text-foreground'
    )

  return (
    <div className="chrome flex h-full flex-col">
      <div className="border-b border-border px-5 py-4">
        <Link
          to="/collection"
          onClick={onNavigate}
          className="font-display text-[1.7rem] font-extrabold leading-none text-foreground transition-opacity hover:opacity-80"
        >
          GlyphLog
        </Link>
        <p className="mt-1.5 text-[10px] text-muted-foreground">Biblioteca personal</p>
      </div>

      <nav aria-label="Navegación principal" className="flex-1 space-y-5 overflow-y-auto px-3 py-4">
        <div className="space-y-1">
          <p className="px-3 pb-1 text-[10px] text-muted-foreground">Menú</p>
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.to === '/' || item.to === '/collection'}
              onClick={onNavigate}
              className={navLinkClass}
            >
              <item.icon className="h-4 w-4 shrink-0" />
              {item.label}
            </NavLink>
          ))}
          <div className="px-3 pt-3">
            <Button asChild className="w-full">
              <Link to="/entries/new" onClick={onNavigate}>
                <Plus className="h-4 w-4" />
                Añadir entrada
              </Link>
            </Button>
          </div>
        </div>
      </nav>

      <div className="flex items-center gap-1 border-t border-border p-3">
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              variant="ghost"
              className="h-auto flex-1 justify-start gap-2.5 px-2 py-1.5"
              aria-label="Menú de perfil"
            >
              <ProfileAvatar avatarUrl={avatarUrl} displayName={displayName} size="sm" />
              <ChevronDown className="ml-auto h-4 w-4 shrink-0 text-muted-foreground" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent
            align="start"
            side="top"
            className="w-56"
            onCloseAutoFocus={closeDrawer}
          >
            <DropdownMenuItem onClick={() => openFromMenu('/profile')} className="cursor-pointer">
              <User className="mr-2 h-4 w-4" />
              Mi perfil
            </DropdownMenuItem>
            <DropdownMenuItem
              onClick={() => openFromMenu('/feedback', originState(pathname))}
              className="cursor-pointer"
            >
              <MessageSquare className="mr-2 h-4 w-4" />
              ¿Echas algo en falta?
            </DropdownMenuItem>
            {profile?.is_admin && (
              <DropdownMenuItem
                onClick={() => openFromMenu('/inbox')}
                className="cursor-pointer"
              >
                <Inbox className="mr-2 h-4 w-4" />
                Buzón (solo tú)
              </DropdownMenuItem>
            )}
            <DropdownMenuSeparator />
            <DropdownMenuItem
              onClick={handleLogout}
              className="cursor-pointer text-destructive focus:text-destructive"
            >
              <LogOut className="mr-2 h-4 w-4" />
              Cerrar sesión
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </div>
  )
}

export function AppLayout() {
  const [menuOpen, setMenuOpen] = useState(false)

  return (
    <div className="min-h-screen bg-background">
      {/* Sidebar fija en escritorio */}
      <aside className="fixed inset-y-0 left-0 z-40 hidden w-64 border-r border-sidebar-border lg:block">
        <SidebarContent />
      </aside>

      <div className="flex min-h-screen flex-col lg:pl-64">
        {/* Topbar slim: búsqueda global + acceso móvil al menú */}
        <header className="sticky top-0 z-30 border-b border-border bg-background/85 backdrop-blur-md">
          <div className="flex items-center gap-2 px-4 py-2.5 sm:gap-3 sm:px-6">
            <Button
              variant="ghost"
              size="icon"
              className="h-11 w-11 lg:hidden"
              onClick={() => setMenuOpen(true)}
              aria-label="Abrir menú de navegación"
            >
              <Menu className="h-5 w-5" />
            </Button>
            <Link
              to="/collection"
              aria-label="Ir a mi colección"
              // En 360 px el nombre recortaba el hueco del buscador: se queda en la barra
            // inferior y en el cajón, donde ya se lee.
            className="hidden font-display text-xl font-extrabold leading-none text-foreground sm:block lg:hidden"
            >
              <span aria-hidden="true">GlyphLog</span>
            </Link>
            <div className="mx-auto w-full max-w-md flex-1">
              <SearchBar />
            </div>
            <ThemeToggle />
          </div>
        </header>

        <ConnectionBanner />

        <main className="flex-1 px-4 pb-28 pt-6 sm:px-6 sm:pt-8 lg:px-10 lg:pb-8">
          <div className="mx-auto w-full max-w-6xl">
            <Suspense fallback={<PageSkeleton />}>
              <Outlet />
            </Suspense>
          </div>
        </main>

        <footer className="border-t border-border px-6 py-4 pb-24 lg:pb-4">
          <p className="text-center text-[11px] text-muted-foreground">
            GlyphLog — tu biblioteca de anime, manga, videojuegos, series y películas
          </p>
        </footer>
      </div>

      {/* Cajón de navegación móvil */}
      <Dialog open={menuOpen} onOpenChange={setMenuOpen}>
        <DialogContent
          className="inset-y-0 left-0 top-0 h-full w-72 max-w-[85vw] translate-x-0 translate-y-0 rounded-none border-r border-sidebar-border p-0 data-[state=closed]:slide-out-to-left data-[state=open]:slide-in-from-left sm:rounded-none [&>button]:hidden"
          aria-label="Menú de navegación"
        >
          <SidebarContent onNavigate={() => setMenuOpen(false)} />
        </DialogContent>
      </Dialog>

      {/* Barra inferior en móvil: los seis destinos de uso diario a un toque. */}
      <BottomNav />

      {/* Widget de chat flotante: solo en pantallas grandes, donde no hay barra
          inferior. En el móvil se llega a GlyphAI desde la barra. */}
      {env.glyphaiEnabled && <ChatWidget />}
    </div>
  )
}
