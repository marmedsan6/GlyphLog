import { act, render, screen } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { beforeEach, describe, expect, it } from 'vitest'
import { rememberReturnTo, takeReturnTo } from '@/lib/return-to'
import { useAuthStore } from '@/stores/auth.store'
import { ProtectedRoute } from './protected-route'

function open(path: string) {
  render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route element={<ProtectedRoute />}>
          <Route path="/profile/simkl" element={<p>Simkl</p>} />
        </Route>
        <Route path="/login" element={<p>Entrar</p>} />
      </Routes>
    </MemoryRouter>
  )
}

describe('ProtectedRoute', () => {
  beforeEach(() => {
    sessionStorage.clear()
    useAuthStore.setState({ isAuthenticated: false })
  })

  it('sin sesión recuerda la página pedida, una sola vez', () => {
    open('/profile/simkl?tab=1')

    expect(screen.getByText('Entrar')).toBeInTheDocument()
    expect(takeReturnTo()).toBe('/profile/simkl?tab=1')
    expect(takeReturnTo()).toBe('/')
  })

  it('no sustituye el perfil por el acceso cuando caduca la sesión', () => {
    rememberReturnTo({ pathname: '/profile', search: '' })
    rememberReturnTo({ pathname: '/login', search: '?sessionExpired=1' })
    expect(takeReturnTo()).toBe('/profile')
    sessionStorage.setItem('glyphlog_return_to', '/login')
    expect(takeReturnTo()).toBe('/')
  })

  it('no guarda el código de autorización de Simkl', () => {
    open('/profile/simkl?code=secreto&state=x')

    expect(takeReturnTo()).toBe('/profile/simkl')
  })

  it('al cerrar sesión no recuerda dónde estaba la persona anterior', () => {
    useAuthStore.setState({ isAuthenticated: true })
    open('/profile/simkl')
    expect(screen.getByText('Simkl')).toBeInTheDocument()

    act(() => useAuthStore.setState({ isAuthenticated: false }))

    expect(screen.getByText('Entrar')).toBeInTheDocument()
    expect(takeReturnTo()).toBe('/')
  })
})
