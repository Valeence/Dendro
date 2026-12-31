import { createReadStream } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));
const dependency = (file: string) => path(`../../node_modules/${file}`);

// Text recognition works without a network, so its engine and its French and English data ship with
// the module. The page loads one of the three cores, depending on what the processor supports.
const OCR = new Map<string, string>([
  ['/ocr/worker.min.js', 'tesseract.js/dist/worker.min.js'],
  ...['lstm', 'simd-lstm', 'relaxedsimd-lstm'].map((core): [string, string] => [
    `/ocr/core/tesseract-core-${core}.wasm.js`,
    `tesseract.js-core/tesseract-core-${core}.wasm.js`,
  ]),
  ...['eng', 'fra'].map((language): [string, string] => [
    `/ocr/tessdata/${language}.traineddata.gz`,
    `@tesseract.js-data/${language}/4.0.0_best_int/${language}.traineddata.gz`,
  ]),
]);

const ocrFiles = (): Plugin => ({
  name: 'dendro-ocr',
  configureServer(server) {
    server.middlewares.use((request, response, next) => {
      const file = OCR.get((request.url ?? '').split('?')[0]);
      if (!file) return next();
      response.setHeader('Content-Type', file.endsWith('.js') ? 'text/javascript' : 'application/octet-stream');
      createReadStream(dependency(file)).on('error', next).pipe(response);
    });
  },
  async generateBundle() {
    for (const [url, file] of OCR) {
      this.emitFile({ type: 'asset', fileName: url.slice(1), source: await readFile(dependency(file)) });
    }
  },
});

export default defineConfig({
  root: path('.'),
  // Dendro's own server keeps its prepared dependencies in `.vite`; both can run at the same time.
  cacheDir: dependency('.vite-capture'),
  resolve: { alias: { '@dendro': path('../../shared') } },
  plugins: [react(), ocrFiles()],
  publicDir: false,
  clearScreen: false,
  build: { outDir: 'dist', emptyOutDir: true },
  server: { strictPort: true, port: 1421, watch: { ignored: ['**/src-tauri/**', '**/target/**'] } },
});
