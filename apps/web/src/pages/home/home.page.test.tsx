import { env } from '@/lib/env'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useAuthStore } from '@/stores/auth.store'
import {
  makeAnime,
  makeCurrentSeason,
  makeGame,
  makeGamesResponse,
  makeMangaResponse,
  makeNextSeason,
} from '@/test/fixtures/discover'
import {
  callsTo,
  fact,
  failWith,
  httpError,
  mockCreateEntry,
  mockGet,
  region,
  renderHome,
  routes,
  seasonLoaded,
  setupHomeApi,
} from '@/test/home-page-harness'

vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', glyphaiEnabled: false, supportKofiUrl: '' },
}))

const discoverCalls = callsTo

beforeEach(() => {
  // Hasta que llega la temporada, el rótulo sale de la fecha de hoy: los datos son de otoño de 2026.
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(new Date(2026, 11, 17, 12, 0))
  setupHomeApi()
})

afterEach(() => {
  vi.useRealTimers()
  useAuthStore.setState({ isAuthenticated: false })
})

describe('HomePage sin sesión', () => {
  it('enlaza el apoyo desde el pie cuando hay una vía configurada', async () => {
    Object.assign(env, { supportKofiUrl: 'https://ko-fi.com/glyphlog' })
    try {
      renderHome()
      await seasonLoaded()
      const footer = within(screen.getByRole('navigation', { name: 'Sobre GlyphLog' }))
      expect(footer.getByRole('link', { name: 'Apoyar GlyphLog' })).toHaveAttribute('href', '/support')
    } finally {
      Object.assign(env, { supportKofiUrl: '' })
    }
  })

  it('CA-23: shows the public frame, every public section and the invitations', async () => {
    renderHome()
    const season = await seasonLoaded()

    const header = within(screen.getByRole('banner'))
    expect(header.getByRole('link', { name: 'Entrar' })).toHaveAttribute('href', '/login')
    expect(header.getByRole('link', { name: 'Crear cuenta' })).toHaveAttribute('href', '/register')
    expect(
      screen.getByText(
        'GlyphLog es tu registro de anime, manga, videojuegos, series y películas. Crea una cuenta y guarda lo que veas aquí en tu biblioteca.'
      )
    ).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Trakt' })).toHaveAttribute('href', 'https://trakt.tv')
    expect(season.getByRole('button', { name: 'Otoño 2026' })).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Lo que más se lee' })).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Los juegos más esperados' })).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Géneros' })).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Mejor valoradas' })).toBeInTheDocument()

    const pace = within(screen.getByRole('heading', { name: 'Tu ritmo' }).parentElement!)
    expect(pace.getByRole('link', { name: 'Crear cuenta' })).toHaveAttribute('href', '/register')

    const forYou = region('Para ti')
    expect(forYou.getByRole('link', { name: 'Crear cuenta gratis' })).toHaveAttribute(
      'href',
      '/register'
    )
    expect(
      forYou.getByText(
        'Cuando tengas unas cuantas series en tu biblioteca, aquí verás qué ver, leer o jugar después y por qué.'
      )
    ).toBeInTheDocument()
    const sample = screen.getByTestId('for-you-sample')
    expect(sample).toHaveAttribute('aria-hidden', 'true')
    expect(sample.querySelectorAll('a, button, [tabindex]')).toHaveLength(0)

    expect(
      screen.getByText('Datos de anime y manga de AniList. Datos de juegos de IGDB.')
    ).toBeInTheDocument()
    expect(screen.queryByRole('link', { name: 'Apoyar GlyphLog' })).not.toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Privacidad' })).toHaveAttribute('href', '/privacy')
    expect(screen.getByRole('link', { name: 'Condiciones de uso' })).toHaveAttribute(
      'href',
      '/terms'
    )
    expect(mockGet.mock.calls.some(([url]) => url.startsWith('/home'))).toBe(false)
    expect(
      screen.queryByRole('navigation', { name: 'Navegación principal' })
    ).not.toBeInTheDocument()
  })

  it('CA-24: switches to the next season with its own feature, grid and subtitle', async () => {
    const user = userEvent.setup()
    renderHome()
    const season = await seasonLoaded()

    const current = season.getByRole('button', { name: 'Otoño 2026' })
    const next = season.getByRole('button', { name: 'Invierno 2027' })
    expect(current).toHaveAttribute('aria-pressed', 'true')
    expect(next).toHaveAttribute('aria-pressed', 'false')
    expect(await season.findByText('50 series en emisión.')).toBeInTheDocument()
    expect(season.getByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()

    await user.click(next)

    expect(next).toHaveAttribute('aria-pressed', 'true')
    expect(current).toHaveAttribute('aria-pressed', 'false')
    expect(discoverCalls('/discover/anime-season')).toContainEqual({ period: 'next' })
    expect(await season.findByRole('heading', { name: 'Invierno serie 1' })).toBeInTheDocument()
    expect(
      season.getByText('Empieza en enero. Estas son las series que más gente está esperando.')
    ).toBeInTheDocument()
    expect(
      within(season.getByRole('list', { name: 'Más series de la temporada' })).getAllByRole(
        'listitem'
      )
    ).toHaveLength(8)
    const addButtons = season.getAllByRole('button', { name: /añadir/i })
    expect(addButtons).toHaveLength(9)
    addButtons.forEach((button) => expect(button).toHaveTextContent('Añadir a pendientes'))
  })

  it('CA-24: the current season shows its feature facts, an 8-item grid and AniList link', async () => {
    renderHome()
    const season = await seasonLoaded()
    await season.findByRole('heading', { name: 'Otoño serie 1' })

    expect(fact('Nota')).toHaveTextContent('8,2 de 10')
    expect(fact('Estudio')).toHaveTextContent('Studio Kiln')
    expect(fact('Episodios')).toHaveTextContent('12')
    expect(fact('Géneros')).toHaveTextContent('Acción, Ciencia ficción')
    expect(
      season.getByRole('button', { name: 'Añadir a pendientes: Otoño serie 1' })
    ).toBeInTheDocument()
    const grid = within(season.getByRole('list', { name: 'Más series de la temporada' }))
    expect(grid.getAllByRole('listitem')).toHaveLength(8)
    expect(grid.getAllByRole('button', { name: /^Añadir: / })).toHaveLength(8)
    expect(grid.getByRole('button', { name: 'Añadir: Otoño serie 2' })).toHaveTextContent(
      /^Añadir$/
    )
    const seeAll = season.getByRole('link', { name: 'Ver las 50 series de otoño' })
    expect(seeAll).toHaveAttribute('href', 'https://anilist.co/search/anime?season=FALL&year=2026')
    expect(seeAll).toHaveAttribute('target', '_blank')
    expect(seeAll).toHaveAttribute('rel', 'noopener noreferrer')
  })

  it('CA-25: manga and games selectors change aria-pressed and the request', async () => {
    const user = userEvent.setup()
    renderHome()
    const manga = region('Lo que más se lee')
    const games = region('Los juegos más esperados')

    expect(await manga.findByText('Ink River', { selector: 'p' })).toBeInTheDocument()
    const newManga = manga.getByRole('button', { name: 'Recién empezados' })
    await user.click(newManga)
    expect(newManga).toHaveAttribute('aria-pressed', 'true')
    expect(manga.getByRole('button', { name: 'En tendencia' })).toHaveAttribute(
      'aria-pressed',
      'false'
    )
    expect(discoverCalls('/discover/manga')).toContainEqual({ list: 'new' })
    expect(await manga.findByText('Fresh Start', { selector: 'p' })).toBeInTheDocument()
    expect(manga.getByRole('link', { name: 'Ver más manga' })).toHaveAttribute('target', '_blank')

    const ranking = within(await games.findByRole('list', { name: 'Juegos más esperados' }))
    const rows = ranking.getAllByRole('listitem')
    expect(rows).toHaveLength(6)
    rows.forEach((row, index) => expect(row).toHaveTextContent(new RegExp(`^${index + 1}`)))
    expect(rows[0]).toHaveTextContent('18.400')
    expect(rows[0]).toHaveTextContent('lo esperan')
    expect(within(rows[0]).getByText('4 de diciembre, PS5 y PC')).toBeInTheDocument()

    const quarter = games.getByRole('button', { name: 'Próximos tres meses' })
    await user.click(quarter)
    expect(quarter).toHaveAttribute('aria-pressed', 'true')
    expect(discoverCalls('/discover/games')).toContainEqual({ window: 'quarter' })
    expect(await games.findByText('Velvet Requiem', { selector: 'p' })).toBeInTheDocument()
  })

  it('enseña los estrenos de series y películas después de la temporada, y cambia de mes', async () => {
    const user = userEvent.setup()
    renderHome()
    await seasonLoaded()
    const titles = screen.getAllByRole('heading', { level: 2 }).map((title) => title.textContent)
    expect(titles.slice(0, 4)).toEqual([
      'Estrenos de series',
      'Estrenos de películas',
      'Lo que más se lee',
      'Los juegos más esperados',
    ])
    expect(screen.queryByRole('button', { name: 'Elegir qué me interesa' })).not.toBeInTheDocument()

    const series = region('Estrenos de series')
    expect(await series.findByText('Salt Lighthouse', { selector: 'p' })).toBeInTheDocument()
    expect(series.getByText('Drama, Ciencia ficción')).toBeInTheDocument()
    expect(series.getByRole('list').querySelector('img')).toHaveAttribute(
      'src',
      '/api/v1/external/images/shows/1/ab/poster.webp'
    )
    await user.click(series.getByRole('button', { name: 'Mes que viene' }))
    expect(await series.findByText('Glass Harbour', { selector: 'p' })).toBeInTheDocument()
    expect(callsTo('/discover/releases')).toContainEqual({ type: 'series', period: 'next' })

    const movies = region('Estrenos de películas')
    await user.click(movies.getByRole('button', { name: 'Mes que viene' }))
    expect(
      await movies.findByText('No hay estrenos de películas para el mes que viene.')
    ).toBeInTheDocument()

    await user.click(series.getByRole('button', { name: 'Quiero verla: Glass Harbour' }))
    expect(await screen.findByText('Para guardarlo necesitas una cuenta.')).toBeInTheDocument()
  })

  it('CA-26: every add button asks for an account and saves nothing', async () => {
    const user = userEvent.setup()
    renderHome()
    const season = await seasonLoaded()
    const manga = region('Lo que más se lee')
    const games = region('Los juegos más esperados')

    await user.click((await season.findAllByRole('button', { name: /^Añadir: / }))[0])
    const notice = await screen.findByText('Para guardarlo necesitas una cuenta.')
    expect(
      within(notice.parentElement!).getByRole('link', { name: 'Crear cuenta' })
    ).toHaveAttribute('href', '/register')

    await user.click(season.getByRole('button', { name: /^Añadir a pendientes: / }))
    await user.click((await manga.findAllByRole('button', { name: /^Quiero leerlo: / }))[0])
    await user.click((await games.findAllByRole('button', { name: /^Lo quiero jugar: / }))[0])

    expect(screen.getByText('Para guardarlo necesitas una cuenta.')).toBeInTheDocument()
    expect(mockCreateEntry).not.toHaveBeenCalled()
    expect(season.queryByText('Añadido a tu lista')).not.toBeInTheDocument()

    await user.click(within(notice.parentElement!).getByRole('link', { name: 'Crear cuenta' }))
    expect(await screen.findByText('Página de registro')).toBeInTheDocument()
  })

  it('CA-29: a failing games service only breaks the games section, and retry asks again', async () => {
    routes['games?month'] = failWith(503, 'No se pudieron cargar los juegos de IGDB.')
    const user = userEvent.setup()
    renderHome()
    const games = region('Los juegos más esperados')

    expect(await games.findByText('No hemos podido cargar los juegos.')).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()
    expect(await screen.findByText('Ink River', { selector: 'p' })).toBeInTheDocument()
    expect(screen.getByText('Mejor valorada uno')).toBeInTheDocument()

    routes['games?month'] = () => makeGamesResponse('month')
    const before = discoverCalls('/discover/games').length
    await user.click(games.getByRole('button', { name: 'Reintentar' }))

    expect(await games.findByText('Ember & Iron', { selector: 'p' })).toBeInTheDocument()
    expect(discoverCalls('/discover/games').length).toBe(before + 1)
  })

  it('CA-29: the section error is announced as an alert and loading as a status', async () => {
    routes['games?month'] = failWith(503)
    let releaseManga: () => void = () => {}
    routes['manga?trending'] = () =>
      new Promise((resolve) => {
        releaseManga = () => resolve(makeMangaResponse())
      })
    renderHome()

    const alert = await region('Los juegos más esperados').findByRole('alert')
    expect(alert).toHaveTextContent('No hemos podido cargar los juegos.')
    expect(
      region('Lo que más se lee').getByRole('status', { name: 'Cargando el manga' })
    ).toBeInTheDocument()
    releaseManga()
    expect(await screen.findByText('Paper Crane', { selector: 'p' })).toBeInTheDocument()
  })

  it('a cover that failed to load does not hide the other season feature cover', async () => {
    const user = userEvent.setup()
    renderHome()
    const season = await seasonLoaded()
    await season.findByRole('heading', { name: 'Otoño serie 1' })

    await user.click(season.getByRole('button', { name: 'Invierno 2027' }))
    await season.findByRole('heading', { name: 'Invierno serie 1' })
    const nextFeatureCover = season
      .getByRole('heading', { level: 3 })
      .parentElement!.querySelector('img')!
    fireEvent.error(nextFeatureCover)
    await waitFor(() =>
      expect(
        season.getByRole('heading', { level: 3 }).parentElement!.querySelector('img')
      ).toBeNull()
    )

    await user.click(season.getByRole('button', { name: 'Otoño 2026' }))
    await season.findByRole('heading', { name: 'Otoño serie 1' })
    expect(
      season.getByRole('heading', { level: 3 }).parentElement!.querySelector('img')
    ).not.toBeNull()
  })

  it('CA-29: a failing season breaks the season block, genres and top rated only', async () => {
    routes['anime-season?current'] = failWith(503)
    renderHome()
    const season = await seasonLoaded()

    expect(await season.findByText('No hemos podido cargar la temporada.')).toBeInTheDocument()
    expect(season.getByRole('button', { name: 'Reintentar' })).toBeInTheDocument()
    const stats = region('La temporada en cifras')
    expect(await stats.findByText('No hemos podido cargar la temporada.')).toBeInTheDocument()
    expect(stats.getByRole('heading', { name: 'Tu ritmo' })).toBeInTheDocument()
    expect(await screen.findByText('Ink River', { selector: 'p' })).toBeInTheDocument()
    expect(await screen.findByText('Ember & Iron', { selector: 'p' })).toBeInTheDocument()
    // El selector sigue rotulado aunque falle la temporada.
    expect(
      season.getByRole('button', {
        name: /^(Invierno|Primavera|Verano|Otoño) \d{4}$/,
        pressed: true,
      })
    ).toBeInTheDocument()
  })

  it('CA-29: a failing manga service only breaks the manga section', async () => {
    routes['manga?trending'] = failWith(503)
    renderHome()

    expect(
      await region('Lo que más se lee').findByText('No hemos podido cargar el manga.')
    ).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()
    expect(await screen.findByText('Ember & Iron', { selector: 'p' })).toBeInTheDocument()
  })

  it('no da el tope de AniList como si fuera el número de series', async () => {
    routes['anime-season?current'] = () => makeCurrentSeason({ total: 5000 })
    renderHome()
    const season = await seasonLoaded()
    expect(await season.findByText('Series en emisión.')).toBeInTheDocument()
    expect(season.getByRole('link', { name: 'Ver todas las series de otoño' })).toBeInTheDocument()
    expect(screen.queryByText(/5000/)).not.toBeInTheDocument()
  })

  it('CA-30: empty lists show their messages', async () => {
    routes['anime-season?current'] = () =>
      makeCurrentSeason({
        items: [],
        total: 0,
        stats: { sample_size: 0, genres: [], top_rated: [] },
      })
    routes['anime-season?next'] = () => makeNextSeason({ items: [], total: 0 })
    routes['games?month'] = () => makeGamesResponse('month', [])
    const user = userEvent.setup()
    renderHome()
    const season = await seasonLoaded()

    expect(await season.findByText('Todavía no hay series para otoño 2026.')).toBeInTheDocument()
    expect(season.queryByRole('heading', { level: 3 })).not.toBeInTheDocument()
    expect(
      await region('Los juegos más esperados').findByText(
        'No hay lanzamientos destacados en este periodo.'
      )
    ).toBeInTheDocument()

    await user.click(season.getByRole('button', { name: 'Invierno 2027' }))
    expect(
      await season.findByText('Todavía no hay series anunciadas para invierno 2027.')
    ).toBeInTheDocument()
  })

  it('CA-30: a game without cover shows a box with its title and no image', async () => {
    routes['games?month'] = () =>
      makeGamesResponse('month', [makeGame({ cover_url: null, title: 'Grave Circuit' })])
    renderHome()

    const row = (await region('Los juegos más esperados').findAllByRole('listitem'))[0]
    expect(row.querySelector('img')).toBeNull()
    expect(within(row).getAllByText('Grave Circuit')).toHaveLength(2)
  })

  it('CA-30: a feature without score, studio or episodes says «Por anunciar»', async () => {
    routes['anime-season?current'] = () => {
      const response = makeCurrentSeason()
      response.items[0] = makeAnime({
        title: 'Sin datos',
        score: null,
        studio: null,
        episodes: null,
        status: 'NOT_YET_RELEASED',
      })
      return response
    }
    renderHome()
    const season = await seasonLoaded()
    await season.findByRole('heading', { name: 'Sin datos' })

    expect(fact('Nota')).toHaveTextContent('Por anunciar')
    expect(fact('Estudio')).toHaveTextContent('Por anunciar')
    expect(fact('Episodios')).toHaveTextContent('Por anunciar')
  })

  it('CA-30: a series still airing without a known episode count says «En emisión»', async () => {
    routes['anime-season?current'] = () => {
      const response = makeCurrentSeason()
      response.items[0] = makeAnime({ title: 'En marcha', episodes: null, status: 'RELEASING' })
      return response
    }
    renderHome()
    const season = await seasonLoaded()
    await season.findByRole('heading', { name: 'En marcha' })

    expect(fact('Episodios')).toHaveTextContent('En emisión')
  })

  it('CA-30: the grid leaves out a missing score', async () => {
    routes['anime-season?current'] = () => {
      const response = makeCurrentSeason()
      response.items[1] = makeAnime({ id: 1, title: 'Sin nota', score: null, studio: 'Shaft' })
      return response
    }
    renderHome()
    const season = await seasonLoaded()
    const item = (await season.findByText('Sin nota', { selector: 'p' })).closest('li')!

    expect(item).toHaveTextContent('Shaft')
    expect(item).not.toHaveTextContent(',')
  })
})

describe('HomePage con sesión', () => {
  it('CA-34: renders inside AppLayout with «Inicio» current and does not redirect', async () => {
    renderHome({ authenticated: true })

    const nav = within(screen.getByRole('navigation', { name: 'Navegación principal' }))
    expect(nav.getByRole('link', { name: 'Inicio' })).toHaveAttribute('aria-current', 'page')
    expect(await screen.findByRole('heading', { name: 'Otoño serie 1' })).toBeInTheDocument()
    expect(screen.queryByText('Página de colección')).not.toBeInTheDocument()
    expect(screen.queryByRole('link', { name: 'Entrar' })).not.toBeInTheDocument()
    expect(screen.queryByText(/GlyphLog es tu registro/)).not.toBeInTheDocument()
    expect(screen.queryByTestId('for-you-sample')).not.toBeInTheDocument()
  })

  it('CA-27, CA-54: adding an anime sends the full pending entry and confirms it', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const season = await seasonLoaded()

    const button = (await season.findAllByRole('button', { name: /^Añadir: / }))[0]
    await user.click(button)

    await waitFor(() => expect(mockCreateEntry).toHaveBeenCalledTimes(1))
    expect(mockCreateEntry.mock.calls[0][0]).toEqual({
      title: 'Otoño serie 2',
      type: 'anime',
      status: 'plan_to_watch',
      year: 2026,
      cover_image: 'https://img.example/lantern.jpg',
      progress_total: 12,
      season: 'fall',
      external_source: 'anilist',
      external_id: '1001',
    })
    const done = await season.findByRole('button', { name: 'Añadido a tu lista: Otoño serie 2' })
    expect(done).toBeDisabled()
  })

  it('CA-27, CA-54: adding a game sends no season nor total and uses IGDB', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const games = region('Los juegos más esperados')

    await user.click((await games.findAllByRole('button', { name: /^Lo quiero jugar: / }))[0])

    await waitFor(() => expect(mockCreateEntry).toHaveBeenCalledTimes(1))
    const sent = mockCreateEntry.mock.calls[0][0]
    expect(sent).toMatchObject({
      title: 'Ember & Iron',
      type: 'game',
      status: 'plan_to_watch',
      year: 2026,
      external_source: 'igdb',
      external_id: '3001',
    })
    expect(sent).not.toHaveProperty('season')
    expect(sent).not.toHaveProperty('progress_total')
    expect(await games.findByRole('button', { name: /^Añadido a tu lista: / })).toBeDisabled()
  })

  it('CA-28: a 409 counts as added and says it was already there', async () => {
    mockCreateEntry.mockRejectedValue(httpError(409, 'Entry already exists'))
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const manga = region('Lo que más se lee')

    await user.click((await manga.findAllByRole('button', { name: /^Quiero leerlo: / }))[0])

    expect(await screen.findByText('Ya estaba en tu biblioteca')).toBeInTheDocument()
    expect(await manga.findByRole('button', { name: /^Añadido a tu lista: / })).toBeDisabled()
  })

  it('CA-28: another error shows its detail and lets the user try again', async () => {
    mockCreateEntry.mockRejectedValue(httpError(500, 'Internal server error'))
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const season = await seasonLoaded()

    await user.click(await season.findByRole('button', { name: /^Añadir a pendientes: / }))

    expect(await screen.findByText('Internal server error')).toBeInTheDocument()
    await waitFor(() =>
      expect(season.getByRole('button', { name: /^Añadir a pendientes: / })).toBeEnabled()
    )
    expect(season.queryByText('Añadido a tu lista')).not.toBeInTheDocument()
  })

  it('CA-28: leaves out a year before 1950 and a cover longer than 500 characters', async () => {
    routes['anime-season?current'] = () => {
      const response = makeCurrentSeason()
      response.items[0] = makeAnime({
        title: 'Clásico',
        season_year: 1920,
        cover_url: `https://img.example/${'a'.repeat(600)}`,
      })
      return response
    }
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const season = await seasonLoaded()

    await user.click(await season.findByRole('button', { name: /^Añadir a pendientes: / }))

    await waitFor(() => expect(mockCreateEntry).toHaveBeenCalledTimes(1))
    const sent = mockCreateEntry.mock.calls[0][0]
    expect(sent.title).toBe('Clásico')
    expect(sent).not.toHaveProperty('year')
    expect(sent).not.toHaveProperty('cover_image')
  })
})

describe('HomePage estilo (RF-14)', () => {
  it.each([
    ['sin sesión', false],
    ['con sesión', true],
  ])(
    'CA-31: %s, the main area has no forced uppercase, monospace, middle dots or arrows',
    async (_label, authenticated) => {
      renderHome({ authenticated })
      await screen.findByRole('heading', { name: 'Otoño serie 1' })
      await screen.findByText('Ink River', { selector: 'p' })
      await screen.findByText('Ember & Iron', { selector: 'p' })
      await screen.findByText('Mejor valorada uno')

      const main = screen.getByRole('main')
      expect(main.querySelectorAll('.uppercase, .font-mono')).toHaveLength(0)
      expect(main.textContent).not.toMatch(/[·→]/)
    }
  )
})
