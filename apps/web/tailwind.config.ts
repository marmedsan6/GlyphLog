import type { Config } from 'tailwindcss'

export default {
  darkMode: ['class'],
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    container: {
      center: true,
      padding: '2rem',
      screens: {
        '2xl': '1400px',
      },
    },
    extend: {
      fontFamily: {
        display: ['"M PLUS 1 Variable"', '"Inter Variable"', 'system-ui', 'sans-serif'],
        sans: ['"Inter Variable"', 'system-ui', 'sans-serif'],
        // Solo para código: la fuente mono del sistema, sin descargar nada.
        mono: ['ui-monospace', 'monospace'],
      },
      boxShadow: {
        card: '0 1px 2px oklch(var(--shadow-ink) / 0.05), 0 14px 34px -18px oklch(var(--shadow-ink) / 0.22)',
        popover:
          '0 2px 6px -2px oklch(var(--shadow-ink) / 0.1), 0 18px 44px -14px oklch(var(--shadow-ink) / 0.28)',
        offset: '3px 3px 0 oklch(var(--shadow-ink) / 0.14)',
        'offset-lg': '6px 6px 0 oklch(var(--shadow-ink) / 0.16)',
        'press-sm': '1px 1px 0 oklch(var(--shadow-ink) / 0.2)',
      },
      colors: {
        // <alpha-value> permite que los modificadores de opacidad (bg-card/70,
        // border-primary/50…) funcionen: sin él, Tailwind 3.x no genera la regla.
        border: 'oklch(var(--border) / <alpha-value>)',
        input: 'oklch(var(--input) / <alpha-value>)',
        ring: 'oklch(var(--ring))',
        background: 'oklch(var(--background) / <alpha-value>)',
        foreground: 'oklch(var(--foreground) / <alpha-value>)',
        primary: {
          DEFAULT: 'oklch(var(--primary) / <alpha-value>)',
          foreground: 'oklch(var(--primary-foreground) / <alpha-value>)',
        },
        secondary: {
          DEFAULT: 'oklch(var(--secondary) / <alpha-value>)',
          foreground: 'oklch(var(--secondary-foreground) / <alpha-value>)',
        },
        destructive: {
          DEFAULT: 'oklch(var(--destructive) / <alpha-value>)',
          foreground: 'oklch(var(--destructive-foreground) / <alpha-value>)',
        },
        muted: {
          DEFAULT: 'oklch(var(--muted) / <alpha-value>)',
          foreground: 'oklch(var(--muted-foreground) / <alpha-value>)',
        },
        accent: {
          DEFAULT: 'oklch(var(--accent) / <alpha-value>)',
          foreground: 'oklch(var(--accent-foreground) / <alpha-value>)',
        },
        popover: {
          DEFAULT: 'oklch(var(--popover) / <alpha-value>)',
          foreground: 'oklch(var(--popover-foreground) / <alpha-value>)',
        },
        card: {
          DEFAULT: 'oklch(var(--card) / <alpha-value>)',
          foreground: 'oklch(var(--card-foreground) / <alpha-value>)',
        },
        success: {
          DEFAULT: 'oklch(var(--success) / <alpha-value>)',
          foreground: 'oklch(var(--success-foreground) / <alpha-value>)',
        },
        warning: 'oklch(var(--warning) / <alpha-value>)',
        info: 'oklch(var(--info) / <alpha-value>)',
        // Etiquetas de tipo de entrada: fondo y texto fijados por cada tema.
        type: {
          anime: 'oklch(var(--type-anime) / <alpha-value>)',
          'anime-foreground': 'oklch(var(--type-anime-foreground) / <alpha-value>)',
          manga: 'oklch(var(--type-manga) / <alpha-value>)',
          'manga-foreground': 'oklch(var(--type-manga-foreground) / <alpha-value>)',
          game: 'oklch(var(--type-game) / <alpha-value>)',
          series: 'oklch(var(--type-series) / <alpha-value>)',
          movie: 'oklch(var(--type-movie) / <alpha-value>)',
          'series-foreground': 'oklch(var(--type-series-foreground) / <alpha-value>)',
          'movie-foreground': 'oklch(var(--type-movie-foreground) / <alpha-value>)',
          'game-foreground': 'oklch(var(--type-game-foreground) / <alpha-value>)',
        },
        chart: {
          anime: 'oklch(var(--chart-anime) / <alpha-value>)',
          manga: 'oklch(var(--chart-manga) / <alpha-value>)',
          game: 'oklch(var(--chart-game) / <alpha-value>)',
          series: 'oklch(var(--chart-series) / <alpha-value>)',
          movie: 'oklch(var(--chart-movie) / <alpha-value>)',
        },
        cover: {
          base: 'oklch(var(--cover-base) / <alpha-value>)',
          shade: 'oklch(var(--cover-shade) / <alpha-value>)',
        },
        sidebar: {
          DEFAULT: 'oklch(var(--sidebar-background) / <alpha-value>)',
          foreground: 'oklch(var(--sidebar-foreground) / <alpha-value>)',
          primary: 'oklch(var(--sidebar-primary) / <alpha-value>)',
          'primary-foreground': 'oklch(var(--sidebar-primary-foreground) / <alpha-value>)',
          accent: 'oklch(var(--sidebar-accent) / <alpha-value>)',
          'accent-foreground': 'oklch(var(--sidebar-accent-foreground) / <alpha-value>)',
          border: 'oklch(var(--sidebar-border) / <alpha-value>)',
          ring: 'oklch(var(--sidebar-ring))',
        },
      },
      borderRadius: {
        lg: 'var(--radius)',
        md: 'calc(var(--radius) - 2px)',
        sm: 'calc(var(--radius) - 4px)',
      },
      keyframes: {
        'accordion-down': {
          from: { height: '0' },
          to: { height: 'var(--radix-accordion-content-height)' },
        },
        'accordion-up': {
          from: { height: 'var(--radix-accordion-content-height)' },
          to: { height: '0' },
        },
      },
      animation: {
        'accordion-down': 'accordion-down 0.2s ease-out',
        'accordion-up': 'accordion-up 0.2s ease-out',
      },
    },
  },
  plugins: [require('tailwindcss-animate')],
} satisfies Config
