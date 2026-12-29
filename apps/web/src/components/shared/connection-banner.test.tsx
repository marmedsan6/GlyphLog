import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'
import { ConnectionBanner } from '@/components/shared/connection-banner'

function setOnLine(value: boolean): void {
  Object.defineProperty(navigator, 'onLine', { value, configurable: true })
}

describe('ConnectionBanner', () => {
  afterEach(() => setOnLine(true))

  it('no ocupa sitio cuando hay red', () => {
    setOnLine(true)
    const { container } = render(<ConnectionBanner />)
    expect(container).toBeEmptyDOMElement()
  })

  it('avisa de que lo que se ve es la última copia guardada', () => {
    setOnLine(false)
    render(<ConnectionBanner />)
    expect(screen.getByRole('status')).toHaveTextContent('Sin conexión')
    expect(screen.getByRole('status')).toHaveTextContent('hasta que vuelva la red no se guarda nada')
  })
})
