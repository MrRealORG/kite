import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

// Tauri serves the built files from disk; keep the bundle small and modern (WebView2 = Chromium).
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: {
    target: 'chrome105',
    cssMinify: 'lightningcss',
    reportCompressedSize: true,
    chunkSizeWarningLimit: 400
  }
});
