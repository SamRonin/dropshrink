import react from '@vitejs/plugin-react'
// `vitest/config` re-exports Vite's defineConfig and types the `test` block.
import { defineConfig } from 'vitest/config'

// Tauri expects a fixed dev port; Vite would otherwise pick a random one.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: 'es2021',
    minify: 'esbuild',
    sourcemap: false,
  },
  // Vitest: node environment by default; DOM-requiring tests opt in with a
  // `@vitest-environment jsdom` docblock at the top of the test file.
  test: {
    include: ['src/**/*.test.{ts,tsx}'],
    environment: 'node',
  },
})
