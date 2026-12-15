import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// `npm run dev` serves the screens on 5173 and passes the WebSocket and the
// API through to the engine (run it with `cargo run -p server -- --dev`).
// changeOrigin makes the engine see its own address, which it checks.
const engine = 'http://127.0.0.1:7700';

export default defineConfig({
  plugins: [svelte()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:7700', ws: true, changeOrigin: true },
      '/api': { target: engine, changeOrigin: true },
    },
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
});
