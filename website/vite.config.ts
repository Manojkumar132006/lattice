import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  base: '/lattice/',
  plugins: [react()],
  build: {
    outDir: 'dist',
    sourcemap: false,
    rollupOptions: {
      output: {
        manualChunks: {
          charts: ['recharts'],
          motion: ['motion'],
          markdown: ['react-markdown', 'remark-gfm', 'rehype-raw', 'rehype-slug'],
          shiki: ['shiki/core'],
        },
      },
    },
  },
});
