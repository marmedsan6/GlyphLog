import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { beforeEach, expect, it, vi } from 'vitest'
import { PrivacyPage } from '@/pages/privacy/privacy.page'
import { TermsPage } from '@/pages/terms/terms.page'

const config = vi.hoisted(() => ({ supportKofiUrl: '', supportGithubUrl: '' }))
vi.mock('@/lib/env', () => ({ env: config }))

const KOFI = 'https://ko-fi.com/glyphlog'
const GITHUB = 'https://github.com/sponsors/glyphlog'

beforeEach(() => {
  config.supportKofiUrl = ''
  config.supportGithubUrl = ''
})

async function renderSupport() {
  window.history.replaceState(null, '', '/support')
  const { App } = await import('@/App')
  render(<App />)
  return screen.findByRole('heading', { level: 1 })
}

it.each([
  [KOFI, GITHUB],
  [KOFI, ''],
  ['', GITHUB],
])('la ruta pública solo ofrece las vías configuradas (%s, %s)', async (kofi, github) => {
  config.supportKofiUrl = kofi
  config.supportGithubUrl = github
  expect(await renderSupport()).toHaveTextContent('Apoyar GlyphLog')
  for (const [name, url] of [
    ['Ko-fi', kofi],
    ['GitHub Sponsors', github],
  ]) {
    const link = screen.queryByRole('link', { name: 'Donar en ' + name })
    if (!url) {
      expect(screen.queryByText(new RegExp(name))).not.toBeInTheDocument()
      continue
    }
    expect(link).toHaveAttribute('href', url)
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
  }
  expect(Boolean(screen.queryByText(/cuenta de GitHub/))).toBe(Boolean(github))
})

it('sin vías configuradas, /support muestra la página de no encontrado', async () => {
  expect(await renderSupport()).toHaveTextContent('Página no encontrada')
  expect(screen.queryByRole('link', { name: /Donar/ })).not.toBeInTheDocument()
})

it.each(['', KOFI])(
  'los textos legales solo mencionan las donaciones si se habilitan (%s)',
  (url) => {
    config.supportKofiUrl = url
    render(
      <MemoryRouter>
        <PrivacyPage />
        <TermsPage />
      </MemoryRouter>
    )
    expect(Boolean(screen.queryByText(/procesador de pago/))).toBe(Boolean(url))
    expect(Boolean(screen.queryByText(/Donar es voluntario/))).toBe(Boolean(url))
    expect(screen.queryByText(/GitHub Sponsors/)).not.toBeInTheDocument()
  }
)
