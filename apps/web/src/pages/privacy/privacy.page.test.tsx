import { describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { PrivacyPage } from './privacy.page'

describe('PrivacyPage', () => {
  it('explica el tratamiento de Companion sin pedir el JWT', () => {
    render(
      <MemoryRouter>
        <PrivacyPage />
      </MemoryRouter>
    )

    expect(screen.getByRole('heading', { name: /^extensión glyphlog companion$/i })).toBeInTheDocument()
    expect(screen.getByText(/código de emparejamiento de 6 caracteres/i)).toBeInTheDocument()
    expect(screen.getAllByText(/token de dispositivo/i).length).toBeGreaterThan(0)
    expect(screen.getByText(/caduca a los 90 días de inactividad/i)).toBeInTheDocument()
    expect(screen.getByText(/Crunchyroll, AnimeFLV y MangaDex/i)).toBeInTheDocument()
    expect(screen.getByText(/No se usa el token de sesión \(JWT\)/i)).toBeInTheDocument()
  })

  it('cubre toda la aplicación e indica cómo reclamar', () => {
    render(
      <MemoryRouter>
        <PrivacyPage />
      </MemoryRouter>
    )

    expect(
      screen.getByRole('heading', { level: 1, name: 'Privacidad de GlyphLog' })
    ).toBeInTheDocument()
    for (const name of [
      'Quién recibe datos',
      'Datos fuera del Espacio Económico Europeo',
      'Asistentes de IA y línea de comandos',
      'Cuánto tiempo se conservan',
      'Tus derechos',
      'Edad mínima',
    ]) {
      expect(screen.getByRole('heading', { name })).toBeInTheDocument()
    }
    expect(screen.getAllByRole('link', { name: 'glyphbox00@gmail.com' })[0]).toHaveAttribute(
      'href',
      'mailto:glyphbox00@gmail.com'
    )
    expect(
      screen.getByRole('link', { name: 'Agencia Española de Protección de Datos' })
    ).toHaveAttribute('href', 'https://www.aepd.es')
  })
})
