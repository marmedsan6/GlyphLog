import { defineConfig, type Plugin } from 'vitest/config'
import react from '@vitejs/plugin-react'
import tsconfigPaths from 'vite-tsconfig-paths'
import { visualizer } from 'rollup-plugin-visualizer'
import path from 'path'

const devProxyTarget = process.env.GLYPHLOG_DEV_PROXY_TARGET ?? 'http://localhost:8000'

// La web se instala como app (etapa 4), así que el service worker tiene que
// saber qué ficheros existen: Vite les pone un hash en el nombre y no se pueden
// escribir a mano. Este plugin emite `sw-assets.json` con lo que ha compilado y
// `public/sw.js` lo precarga al instalarse. Son 15 líneas frente a meter
// `vite-plugin-pwa` entero para lo único que hace falta aquí.
function serviceWorkerAssets(): Plugin {
  return {
    name: 'glyphlog-sw-assets',
    apply: 'build',
    generateBundle(_options, bundle) {
      // Las fuentes vienen partidas por alfabeto y aquí solo se usan las
      // latinas: precachear el cirílico y el griego sería descargar de más.
      const assets = Object.keys(bundle)
        .filter(
          (file) =>
            /\.(js|css|png|svg|webmanifest)$/.test(file) || /latin.*\.woff2$/.test(file)
        )
        .map((file) => `/${file}`)
      this.emitFile({
        type: 'asset',
        fileName: 'sw-assets.json',
        source: JSON.stringify(assets),
      })
    },
  }
}

export default defineConfig({
  // Identifica lo que hay publicado en los avisos de fallo. El número de package.json no
  // cambia y en la imagen de Docker no hay historial de Git.
  define: {
    __APP_VERSION__: JSON.stringify(new Date().toISOString().slice(0, 16)),
  },
  plugins: [
    react(),
    tsconfigPaths(),
    serviceWorkerAssets(),
    visualizer({
      filename: './dist/stats.html',
      open: false,
      gzipSize: true,
      brotliSize: true,
    }),
  ],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  test: {
    environment: 'happy-dom',
    // Node 26 trae su propio localStorage, que tapa el de happy-dom y rompe las pruebas.
    // Node 20 no conoce la opción.
    execArgv: process.allowedNodeEnvironmentFlags.has('--no-experimental-webstorage')
      ? ['--no-experimental-webstorage']
      : [],
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    env: { NODE_ENV: 'test' },
    coverage: {
      provider: 'v8',
      reporter: ['lcov', 'text'],
      reportsDirectory: './coverage',
      include: ['src/**/*.{ts,tsx}'],
      exclude: ['src/**/*.test.{ts,tsx}', 'src/test/**', 'src/types/api.d.ts', 'src/main.tsx', 'src/vite-env.d.ts'],
    },
  },
  server: {
    port: 5173,
    // Proxy para evitar problemas de CORS en desarrollo.
    // Las llamadas a /api se redirigen al backend sin exponer la URL en el cliente.
    proxy: {
      '/api': {
        target: devProxyTarget,
      },
      '/uploads': {
        target: devProxyTarget,
      },
    },
  },
})
