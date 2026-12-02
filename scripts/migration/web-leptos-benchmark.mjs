import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { existsSync, mkdtempSync, readFileSync, rmdirSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { cpus, tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as pause } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { serve } from './web-leptos-server.mjs'

const { chromium, expect } = createRequire(new URL('../../apps/e2e/package.json', import.meta.url))('@playwright/test')
const local = (path) => fileURLToPath(new URL(`../../${path}`, import.meta.url))
const tokenKey = 'glyphlog_access_token'
const account = { email: 'web-pilot@fixture.example', password: 'Pilot-Collection-Only-42!' }
const prefix = `glyphlog-web-pilot-${randomUUID().slice(0, 8)}`
const database = `${prefix}-db`
const api = `${prefix}-api`
const creds = 'glyphlog:web-pilot-fixture'
const fixtureKey = 'glyphlog-web-pilot-fixture-key-never-use-outside-this-benchmark'
const buildFiles = ['apps/web/dist/index.html', 'apps/web-leptos/dist/index.html']
const routes = { react: '/collection', leptos: '/leptos/collection' }
const docker = (...args) => execFileSync('docker', args, { encoding: 'utf8' }).trim()
const portOf = (name, port) => Number(docker('port', name, `${port}/tcp`).split(':').at(-1))

async function waitFor(probe, description) {
  for (let attempt = 0; attempt < 30; attempt++) {
    if (await probe()) return
    await pause(500)
  }
  throw new Error(`Esperando ${description}: no estuvo disponible en 15 segundos`)
}

async function fixture(work, image, cleanup) {
  docker('network', 'create', prefix)
  cleanup.push(() => docker('network', 'rm', prefix))
  docker('run', '-d', '--name', database, '--network', prefix, '-p', '127.0.0.1::5432',
    '-e', 'POSTGRES_USER=glyphlog', '-e', 'POSTGRES_PASSWORD=web-pilot-fixture',
    '-e', 'POSTGRES_DB=glyphlog', 'postgres:15-alpine')
  cleanup.push(() => docker('rm', '-fv', database))
  // Con -h no se acepta el socket del Postgres temporal de initdb.
  docker('exec', database, 'sh', '-ec',
    'for i in $(seq 1 30); do pg_isready -h 127.0.0.1 -U glyphlog && exit 0; sleep 1; done; exit 1')
  const ini = readFileSync(local('apps/api/alembic.ini'), 'utf8')
    .replace(/^script_location = alembic$/m, () => `script_location = ${local('apps/api/alembic').replaceAll('\\', '/').replaceAll('%', '%%')}`)
  const migration = join(work, 'alembic.ini')
  writeFileSync(migration, ini)
  const python = process.env.PYTHON || local(process.platform === 'win32'
    ? 'apps/api/.venv/Scripts/python.exe' : 'apps/api/.venv/bin/python')
  // Ejecutar fuera del repositorio evita que settings de Alembic cargue un .env real.
  execFileSync(python, ['-m', 'alembic', '-c', migration, 'upgrade', 'head'], {
    cwd: work, stdio: 'inherit',
    env: { ...process.env,
      SECRET_KEY: fixtureKey,
      DATABASE_URL: `postgresql+asyncpg://${creds}@127.0.0.1:${portOf(database, 5432)}/glyphlog`,
    },
  })
  docker('run', '-d', '--name', api, '--network', prefix, '-p', '127.0.0.1::8000',
    '-e', `DATABASE_URL=postgresql://${creds}@${database}/glyphlog`, '-e', `SECRET_KEY=${fixtureKey}`,
    '-e', 'ACCESS_TOKEN_EXPIRE_MINUTES=60', '-e', 'RATE_LIMIT_LOGIN=30/minute', image)
  cleanup.push(() => docker('rm', '-fv', api))
  const upstream = `http://127.0.0.1:${portOf(api, 8000)}`
  await waitFor(async () => {
    try { return (await fetch(`${upstream}/health`)).ok }
    catch (error) {
      if (['ECONNREFUSED', 'ECONNRESET'].includes(error.cause?.code)) return false
      throw error
    }
  }, 'la API Rust')
  return upstream
}

async function json(origin, path, init) {
  const response = await fetch(`${origin}/api/v1${path}`, init)
  if (!response.ok) {
    throw new Error(`${init?.method ?? 'GET'} ${path}: HTTP ${response.status} ${await response.text()}`)
  }
  return response.json()
}

async function seed(origin) {
  const post = (body) => ({
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
  })
  await json(origin, '/auth/register', post({ ...account, username: 'Web Pilot' }))
  const { access_token: jwt } = await json(origin, '/auth/login', post(account))
  const headers = { Authorization: `Bearer ${jwt}` }
  const types = ['anime', 'manga', 'game']
  const statuses = ['watching', 'completed', 'on_hold', 'dropped', 'plan_to_watch']
  for (let i = 0; i < 210; i++) {
    const body = new URLSearchParams({
      title: `Piloto ${String(i + 1).padStart(3, '0')}`,
      type: types[i % types.length], status: statuses[i % statuses.length],
      year: String(1990 + i % 36), progress_total: String(12 + i % 30),
    })
    if (i % 7 !== 0) body.set('rating', String(1 + i % 10))
    await json(origin, '/entries', { method: 'POST', headers, body })
  }
  const page = await json(origin, '/entries?limit=15', { headers })
  assert.equal(page.total, 210)
  assert.equal(page.total_pages, 14)
  assert.equal(page.entries.length, 15)
  return { jwt, firstTitle: page.entries[0].title }
}

async function browserPage(browser, origin, jwt) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: 'light' })
  if (jwt) {
    await context.addInitScript(({ origin, tokenKey, jwt }) => {
      if (location.origin === origin) sessionStorage.setItem(tokenKey, jwt)
    }, { origin, tokenKey, jwt })
  }
  return { context, page: await context.newPage() }
}

const cardTitles = (page) => page.getByRole('heading', { name: /^Piloto \d{3}$/ })
const kind = (page, label) => page.getByRole('button', { name: label, exact: true })
const pager = (page) => page.getByRole('navigation', { name: 'Paginación de colección' })

async function tabTo(page, control) {
  for (let tabs = 0; tabs < 90; tabs++) {
    if (await control.evaluate((element) => element === document.activeElement)) return
    await page.keyboard.press('Tab')
  }
  throw new Error(`El control no es alcanzable con Tab: ${await control.textContent()}`)
}

async function verifyKeyboard(page, version) {
  const manga = kind(page, 'Manga')
  await tabTo(page, manga)
  await page.keyboard.press('Space')
  await expect(manga).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByText('70 entradas archivadas')).toBeVisible()
  await expect(page).toHaveURL(/[?&]type=manga/)
  if (version === 'react') {
    const sort = page.getByRole('button', { name: /^Ordenar por:/ })
    await tabTo(page, sort)
    await page.keyboard.press('Enter')
    const option = page.getByRole('menuitemradio', { name: 'Título A-Z' })
    await expect(option).toBeVisible()
    for (let steps = 0; steps < 7; steps++) {
      if (await option.evaluate((element) => document.activeElement === element)) break
      await page.keyboard.press('ArrowDown')
    }
    await expect(option).toBeFocused()
    await page.keyboard.press('Enter')
    await expect(sort).toBeFocused()
  } else {
    const sort = page.getByRole('combobox', { name: 'Ordenar por:' })
    await tabTo(page, sort)
    await page.keyboard.press('Home')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await expect(sort).toHaveValue('title:asc')
  }
  await expect(page).toHaveURL(/[?&]sort_by=title/)
  await expect(cardTitles(page).first()).toHaveText('Piloto 002')
  const next = pager(page).getByRole('button', { name: 'Siguiente' })
  await tabTo(page, next)
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/[?&]page=2/)
  await expect(pager(page).getByRole('button', { name: '2', exact: true })).toHaveAttribute('aria-current', 'page')
  await expect(cardTitles(page).first()).toHaveText('Piloto 047')
  await page.goBack()
  await expect(cardTitles(page).first()).toHaveText('Piloto 002')
}

async function audit(browser, version, origin, jwt, axePath) {
  const { context, page } = await browserPage(browser, origin, jwt)
  try {
    await page.goto(origin + routes[version])
    await expect(cardTitles(page)).toHaveCount(15)
    await page.addScriptTag({ path: axePath })
    const accessibility = await page.evaluate(async () => {
      await document.fonts.ready
      const { violations } = await axe.run()
      return violations.map(({ id, impact, nodes }) => ({
        id, impact, count: nodes.length, example: nodes[0].target,
      }))
    })
    const result = { version, accessibility, keyboard: 'pass' }
    try {
      await verifyKeyboard(page, version)
    } catch (error) {
      result.keyboard = error.message
    }
    return result
  } finally { await context.close() }
}

async function verifyPilot(browser, origin, jwt) {
  const { context, page } = await browserPage(browser, origin)
  try {
    await page.goto(origin + routes.leptos)
    await page.getByLabel('Correo electrónico').fill(account.email)
    await page.getByLabel('Contraseña').fill(account.password)
    await page.getByRole('button', { name: 'Iniciar sesión' }).click()
    await expect(cardTitles(page)).toHaveCount(15)
    assert(await page.evaluate((key) => sessionStorage.getItem(key), tokenKey))

    await page.goto(`${origin}${routes.leptos}?type=game&search=Piloto+02&sort_by=title&sort_order=asc`)
    await expect(kind(page, 'Juego')).toHaveAttribute('aria-pressed', 'true')
    await expect(cardTitles(page)).toHaveText(['Piloto 021', 'Piloto 024', 'Piloto 027'])
    const field = page.getByLabel('Buscar en la colección')
    await field.fill('No existe en el fixture')
    await field.press('Enter')
    await expect(page.getByRole('status')).toHaveText('Aún no tienes entradas en tu colección.')
    await page.getByRole('button', { name: 'Limpiar búsqueda' }).click()
    await expect(cardTitles(page)).toHaveCount(15)
  } finally { await context.close() }

  const retryCase = await browserPage(browser, origin, jwt)
  try {
    let pendingResponse
    const entries = '**/api/v1/entries?**'
    await retryCase.page.route(entries, (route) => {
      pendingResponse = route
    }, { times: 1 })
    await retryCase.page.goto(origin + routes.leptos)
    const status = retryCase.page.getByRole('status')
    await expect(status).toHaveText('Cargando colección…')
    await expect.poll(() => Boolean(pendingResponse), { message: 'No se interceptó la solicitud de colección' }).toBe(true)
    await pendingResponse.fulfill({ status: 500 })
    await expect(retryCase.page.getByRole('alert')).toContainText('HTTP 500')
    await retryCase.page.getByRole('button', { name: 'Reintentar' }).click()
    await expect(cardTitles(retryCase.page)).toHaveCount(15)
  } finally { await retryCase.context.close() }
}

async function measure(browser, origin, version, cpu, jwt, firstTitle) {
  const { context, page } = await browserPage(browser, origin, jwt)
  try {
    const cdp = await context.newCDPSession(page)
    await cdp.send('Network.enable')
    await cdp.send('Network.setCacheDisabled', { cacheDisabled: true })
    await cdp.send('Emulation.setCPUThrottlingRate', { rate: cpu })
    await page.addInitScript(({ firstTitle }) => {
      const observer = new MutationObserver(() => {
        const title = [...document.querySelectorAll('main h2, main h3')].find((h) => h.textContent === firstTitle)
        const manga = [...document.querySelectorAll('button')].find((button) => button.textContent.trim() === 'Manga')
        if (!title || !manga || manga.disabled) return
        observer.disconnect()
        requestAnimationFrame(() => requestAnimationFrame(() => {
          // El segundo frame permite pintar la tarjeta antes de disparar la misma acción en ambos clientes.
          const firstData = performance.now()
          const resources = performance.getEntriesByType('resource')
            .filter((record) => /\.(js|wasm|css)$/.test(new URL(record.name).pathname))
            .map(({ name, decodedBodySize, encodedBodySize }) => ({
              path: new URL(name).pathname, raw: decodedBodySize, gzip: encodedBodySize,
            }))
          const push = history.pushState
          history.pushState = function (...args) {
            const result = push.apply(this, args)
            if (new URL(location.href).searchParams.get('type') === 'manga') {
              window.pilotMetrics = { firstData, interactive: performance.now(), resources }
              history.pushState = push
            }
            return result
          }
          manga.click()
        }))
      })
      observer.observe(document, { childList: true, subtree: true })
    }, { firstTitle })
    await page.goto(origin + routes[version], { waitUntil: 'domcontentloaded' })
    await page.waitForFunction(() => window.pilotMetrics, { polling: 'raf', timeout: 10_000 })
    const sample = await page.evaluate(() => window.pilotMetrics)
    assert(sample.resources.every(({ gzip, raw }) => gzip > 0 && raw >= gzip))
    await expect(page.getByText('70 entradas archivadas')).toBeVisible()
    return sample
  } finally { await context.close() }
}

const median = (values) => {
  const sorted = values.slice().sort((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return (sorted[middle] + sorted[middle - 1]) / 2
}

for (const path of buildFiles) assert(existsSync(local(path)), `Falta build: ${path}`)
const initialAssets = new Set(
  [...readFileSync(local(buildFiles[0]), 'utf8').matchAll(/\b(?:src|href)="([^"]+\.(?:js|css))"/g)]
    .map(([, path]) => path)
)
const image = process.env.GLYPHLOG_PILOT_API_IMAGE
const axePath = process.argv[2]
assert(image && axePath && existsSync(axePath), 'Ejecuta web-leptos.sh benchmark')
const work = mkdtempSync(join(tmpdir(), 'glyphlog-web-pilot-'))
const cleanup = []
let server
let browser
try {
  const upstream = await fixture(work, image, cleanup)
  const served = await serve(upstream)
  server = served.server
  const { origin } = served
  const { jwt, firstTitle } = await seed(origin)
  browser = await chromium.launch({ headless: true })
  console.log(JSON.stringify({ node: process.version, chromium: browser.version(), host: cpus()[0].model,
    api: docker('image', 'inspect', '--format', '{{.Id}}', image), seed: 210, firstTitle }))
  await verifyPilot(browser, origin, jwt)
  console.log('Leptos: login, URL directa, búsqueda, vacío, carga, error y reintento verificados.')
  const keyboardFailures = []
  for (const version of Object.keys(routes)) {
    const result = await audit(browser, version, origin, jwt, axePath)
    console.log(JSON.stringify(result))
    if (result.keyboard !== 'pass') keyboardFailures.push(`${version}: ${result.keyboard}`)
  }
  for (const cpu of [1, 4]) {
    const samples = { react: [], leptos: [] }
    for (let i = 0; i < 10; i++) {
      for (const version of i % 2 === 0 ? ['react', 'leptos'] : ['leptos', 'react']) {
        samples[version].push(await measure(browser, origin, version, cpu, jwt, firstTitle))
      }
    }
    for (const [version, runs] of Object.entries(samples)) {
      const resources = runs[0].resources
        .map((asset) => ({ ...asset, phase: version === 'leptos' || initialAssets.has(asset.path) ? 'initial' : 'route' }))
        .sort((a, b) => a.path.localeCompare(b.path))
      for (const sample of runs) {
        assert.deepEqual(sample.resources.map((asset) => asset.path).sort(), resources.map((asset) => asset.path).sort())
      }
      console.log(JSON.stringify({ version, cpu, runs: runs.length,
        firstDataMs: median(runs.map((run) => run.firstData)).toFixed(1),
        interactiveMs: median(runs.map((run) => run.interactive)).toFixed(1),
        resources,
      }))
    }
  }
  assert.equal(keyboardFailures.length, 0, keyboardFailures.join('\n'))
} finally {
  if (browser) await browser.close()
  if (server) await new Promise((resolve) => server.close(resolve))
  for (const dispose of cleanup.reverse()) dispose()
  rmSync(join(work, 'alembic.ini'), { force: true })
  rmdirSync(work)
}
