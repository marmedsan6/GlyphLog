import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import tsconfigPaths from 'vite-tsconfig-paths'
import { visualizer } from 'rollup-plugin-visualizer'
import path from 'path'

const devProxyTarget = process.env.GLYPHLOG_DEV_PROXY_TARGET ?? 'http://localhost:8000'

export default defineConfig({
  plugins: [
    react(),
    tsconfigPaths(),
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
