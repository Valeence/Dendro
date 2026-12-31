import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

export default defineConfig({
  root: path('.'),
  // Each server keeps its prepared dependencies apart, so they can run at the same time.
  cacheDir: path('../../node_modules/.vite-components'),
  resolve: { alias: { '@dendro': path('../../shared') } },
  plugins: [react()],
  publicDir: false,
  clearScreen: false,
  build: { outDir: 'dist', emptyOutDir: true },
  server: { strictPort: true, port: 1424, watch: { ignored: ['**/src-tauri/**', '**/target/**'] } },
});
