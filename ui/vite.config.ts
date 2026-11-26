import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';

// asciidoctor.js ships a self-contained browser build; without the alias the
// worker bundle resolves the Node entry and drags in fs/path shims.
const asciidoctorBrowser = fileURLToPath(
  new URL('./node_modules/@asciidoctor/core/build/browser/index.js', import.meta.url),
);

// Tauri expects a fixed dev port and serves the built files from dist/.
export default defineConfig({
  clearScreen: false,
  resolve: { alias: { '@asciidoctor/core': asciidoctorBrowser } },
  // fs.allow: the dev-only browser preview reads ../tests/corpus etc.
  server: { port: 5173, strictPort: true, fs: { allow: ['..', '../..'] } },
  build: {
    target: 'es2022',
    outDir: 'dist',
    sourcemap: false,
    chunkSizeWarningLimit: 2000,
    rolldownOptions: {
      onwarn(warning, defaultHandler) {
        // wavedrom/lib/eva.js: unused browser helper, blocked by CSP anyway.
        if (warning.code === 'EVAL' && warning.id?.includes('wavedrom')) return;
        defaultHandler(warning);
      },
    },
  },
  worker: { format: 'es' },
});
