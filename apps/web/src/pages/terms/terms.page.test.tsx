import { describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { TermsPage } from './terms.page'

describe('TermsPage', () => {
  it('indica la edad mínima, el contacto y la política de privacidad', () => {
    render(
      <MemoryRouter>
        <TermsPage />
      </MemoryRouter>
    )

    expect(
      screen.getByRole('heading', { level: 1, name: 'Condiciones de uso' })
    ).toBeInTheDocument()
    expect(screen.getByText(/al menos 14 años/i)).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'glyphbox00@gmail.com' })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'política de privacidad' })).toHaveAttribute(
      'href',
      '/privacy'
    )
  })
})
