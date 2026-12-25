import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// The bridge has these files built in and knows them by name (bridge/src/ui.rs), so no hashes.
export default defineConfig({
  base: '/tableston/',
  plugins: [react()],
  build: {
    assetsInlineLimit: 0,
    rollupOptions: {
      output: { entryFileNames: 'app.js', chunkFileNames: '[name].js', assetFileNames: (a) => (a.names?.[0]?.endsWith('.css') ? 'app.css' : '[name][extname]') },
    },
  },
  // npm run dev: pages from Vite, answers from the running bridge
  server: { proxy: { '/tableston/api': { target: 'http://127.0.0.1:18766', changeOrigin: true } } },
});
