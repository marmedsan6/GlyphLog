import { AppLayout } from '@/components/shared/app-layout'
import { useAuth } from '@/hooks/useAuth'
import { PublicHomeLayout } from './public-home-layout'

// La portada es la misma ruta con y sin sesión; solo cambia el marco (D-12).
export function HomeFrame() {
  const { isAuthenticated } = useAuth()
  return isAuthenticated ? <AppLayout /> : <PublicHomeLayout />
}
