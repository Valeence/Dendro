import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  resolve: { alias: { '@dendro': fileURLToPath(new URL('./shared', import.meta.url)) } },
  plugins: [react()],
  publicDir: false,
  clearScreen: false,
  build: { outDir: 'dist/hub', emptyOutDir: true },
  server: { strictPort: true, port: 1420, watch: { ignored: ['**/src-tauri/**', '**/target/**'] } },
});
