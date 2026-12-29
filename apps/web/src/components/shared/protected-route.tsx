import { useState } from 'react'
import { Navigate, Outlet, useLocation } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { rememberReturnTo } from '@/lib/return-to'

// Wrapper para rutas que requieren autenticación.
// Si no hay sesión activa, redirige a /login y recuerda la página pedida.
export function ProtectedRoute() {
  const { isAuthenticated } = useAuth()
  const location = useLocation()
  // Al cerrar sesión no se recuerda: quien entre después puede ser otra persona.
  const [arrivedWithoutSession] = useState(!isAuthenticated)

  if (!isAuthenticated) {
    if (arrivedWithoutSession) rememberReturnTo(location)
    return <Navigate to="/login" replace />
  }

  return <Outlet />
}
