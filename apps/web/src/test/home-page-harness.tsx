import { vi } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { AxiosError, type AxiosResponse, type AxiosRequestConfig } from 'axios'
import { HomeFrame } from '@/pages/home/home-frame'
import { HomePage } from '@/pages/home/home.page'
import { apiClient } from '@/lib/api-client'
import * as entryService from '@/services/entry.service'
import * as profileService from '@/services/profile.service'
import { useAuthStore } from '@/stores/auth.store'
import { createTestQueryClient } from '@/test/create-test-query-client'
import {
  makeCurrentSeason,
  makeGame,
  makeGamesResponse,
  makeManga,
  makeMangaResponse,
  makeNextSeason,
  makeReleases,
} from '@/test/fixtures/discover'
import { makeForYou, makeHomeMe } from '@/test/fixtures/home'
import { makeProfile } from '@/test/fixtures/profile'
import type { EntryResponse, EntryType } from '@/types'

// Arnés común de los tests de la portada. Cada fichero de test debe declarar antes
// `vi.mock('@/lib/api-client')` y `vi.mock('@/services/entry.service')` (vi.mock se
// eleva por fichero), y llamar a `setupHomeApi()` en su `beforeEach`.

export type Responder = () => unknown

export const mockGet = vi.mocked(apiClient.get)
export const mockCreateEntry = vi.mocked(entryService.createEntry)

// Respuestas por clave: «ruta?parámetro» para /discover/* («anime-season?current», con varios
// separados por «/») y
// la ruta sin barra inicial para /home/* («home/me»). Una función que lanza simula un
// error.
export const routes: Record<string, Responder> = {}

function defaultRoutes(): Record<string, Responder> {
  return {
    'anime-season?current': () => makeCurrentSeason(),
    'anime-season?next': () => makeNextSeason(),
    'manga?trending': () =>
      makeMangaResponse('trending', [makeManga(), makeManga({ id: 2002, title: 'Ink River' })]),
    'manga?new': () => makeMangaResponse('new', [makeManga({ id: 2100, title: 'Fresh Start' })]),
    'games?month': () => makeGamesResponse('month'),
    'games?quarter': () =>
      makeGamesResponse('quarter', [makeGame({ id: 3100, title: 'Velvet Requiem', hypes: 41200 })]),
    'releases?series/current': () => makeReleases('series', ['Salt Lighthouse']),
    'releases?series/next': () => makeReleases('series', ['Glass Harbour']),
    'releases?movie/current': () => makeReleases('movie', ['Paper Moons']),
    'releases?movie/next': () => makeReleases('movie', []),
    'home/me': () => makeHomeMe(),
    'home/for-you': () => makeForYou(),
  }
}

export function httpError(status: number, detail: string): AxiosError {
  return new AxiosError(detail, String(status), undefined, undefined, {
    status,
    data: { detail },
  } as AxiosResponse)
}

export function failWith(status: number, detail = 'Fallo'): Responder {
  return () => {
    throw httpError(status, detail)
  }
}

// Parámetros de cada llamada a una ruta («/discover/games», «/home/me»…).
export function callsTo(path: string): unknown[] {
  return mockGet.mock.calls.filter(([url]) => url === path).map(([, config]) => config?.params)
}

// El perfil de la sesión. Cada fichero declara `vi.mock('@/services/profile.service')`.
export const mockGetProfile = vi.mocked(profileService.getProfile)
export const mockUpdateProfile = vi.mocked(profileService.updateProfile)

export function setupHomeApi(): void {
  mockGetProfile.mockReset()
  mockGetProfile.mockResolvedValue(makeProfile())
  mockUpdateProfile.mockReset()
  for (const key of Object.keys(routes)) delete routes[key]
  Object.assign(routes, defaultRoutes())
  mockGet.mockReset()
  mockGet.mockImplementation(async (url: string, config?: AxiosRequestConfig) => {
    const param = Object.values((config?.params ?? {}) as Record<string, string>).join('/')
    const path = url.replace(/^\/(discover\/)?/, '')
    const respond = routes[param ? `${path}?${param}` : path]
    if (!respond) throw httpError(404, `Sin respuesta simulada para ${url}`)
    return { data: await respond() }
  })
  mockCreateEntry.mockReset()
  mockCreateEntry.mockResolvedValue({ id: 'nueva' } as EntryResponse)
}

// Con sesión, el perfil ya está en la caché, como al abrir la web por segunda vez. Con
// `hidden`, la cuenta tiene esos tipos apagados.
export function renderHome({
  authenticated = false,
  hidden = [],
}: { authenticated?: boolean; hidden?: EntryType[] } = {}) {
  useAuthStore.setState({ isAuthenticated: authenticated })
  const client = createTestQueryClient()
  if (authenticated) client.setQueryData(['profile'], makeProfile({ hidden_types: hidden }))
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={['/']}>
        <Routes>
          <Route element={<HomeFrame />}>
            <Route path="/" element={<HomePage />} />
          </Route>
          <Route path="/register" element={<p>Página de registro</p>} />
          <Route path="/login" element={<p>Página de entrada</p>} />
          <Route path="/collection" element={<p>Página de colección</p>} />
          <Route path="/chat" element={<p>Página de GlyphAI</p>} />
          <Route path="/entries/:id" element={<p>Ficha de la entrada</p>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  )
}

export function region(name: string) {
  return within(screen.getByRole('region', { name }))
}

// Valor de un dato de la destacada (<dt>/<dd>).
export function fact(term: string) {
  return screen.getByText(term, { selector: 'dt' }).nextElementSibling as HTMLElement
}

export async function seasonLoaded() {
  return within(await screen.findByRole('region', { name: 'Temporada de anime' }))
}
