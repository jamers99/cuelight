import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// `npm run dev` serves the screens on 5173 and passes the WebSocket through
// to the engine (run it with `cargo run -p server -- --dev`).
export default defineConfig({
  plugins: [svelte()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:7700', ws: true },
    },
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
});
