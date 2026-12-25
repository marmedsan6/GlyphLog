import { beforeEach, describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useThemeStore } from '@/stores/theme.store'
import { ThemeProvider } from './theme-provider'
import { ThemeSelector } from './theme-selector'

function renderSelector() {
  render(
    <ThemeProvider>
      <ThemeSelector />
    </ThemeProvider>
  )
}

describe('ThemeSelector', () => {
  beforeEach(() => {
    localStorage.clear()
    useThemeStore.setState({ theme: 'light', colorTheme: 'mando' })
  })

  it('offers one named radio per theme and marks the active one', () => {
    renderSelector()

    expect(screen.getByRole('group', { name: 'Tema de color' })).toBeInTheDocument()
    expect(screen.getAllByRole('radio')).toHaveLength(3)
    expect(screen.getByRole('radio', { name: 'Mando de 16 bits' })).toBeChecked()
    expect(screen.getByRole('radio', { name: 'Metro' })).not.toBeChecked()
    expect(screen.getByRole('radio', { name: 'Sala de cine' })).not.toBeChecked()
  })

  it('applies and stores the chosen theme at once', async () => {
    renderSelector()

    await userEvent.click(screen.getByRole('radio', { name: 'Sala de cine' }))

    expect(screen.getByRole('radio', { name: 'Sala de cine' })).toBeChecked()
    expect(document.documentElement.dataset.theme).toBe('sala-de-cine')
    expect(localStorage.getItem('glyphlog-color-theme')).toBe('sala-de-cine')
  })

  it('can be operated with the keyboard', async () => {
    renderSelector()

    await userEvent.tab()
    expect(screen.getByRole('radio', { name: 'Mando de 16 bits' })).toHaveFocus()

    await userEvent.keyboard('{ArrowRight}')
    expect(screen.getByRole('radio', { name: 'Metro' })).toBeChecked()
    expect(document.documentElement.dataset.theme).toBe('metro')
  })
})
