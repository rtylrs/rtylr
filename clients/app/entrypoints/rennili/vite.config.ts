/// <reference types='vitest' />
import { defineConfig } from 'vite';
import { guideContent } from '../../../packages/guide/vite.ts';
import react from '@vitejs/plugin-react';
import svgr from 'vite-plugin-svgr';

// rennili.rtylr.com: the pager module of the Portal source, with its own
// index.html (brand, link previews, icons) and its own Pages project.
export default defineConfig(() => ({
  root: __dirname,
  cacheDir: './node_modules/.vite',
  base: '/',
  plugins: [
    react(),
    guideContent(),
    svgr({
      svgrOptions: {
        ref: true,
      },
    }),
  ],
  resolve: {
    dedupe: [
      'react',
      'react-dom',
      'react/jsx-runtime',
      'react-dom/client',
      'i18next',
      'react-i18next',
    ],
  },
  server: {
    port: 5186,
    host: true,
    strictPort: true,
    hmr: {
      overlay: false,
    },
  },
  preview: {
    port: 5186,
    host: 'localhost',
    strictPort: true,
  },
  build: {
    outDir: '../../dist/rennili',
    emptyOutDir: true,
    reportCompressedSize: true,
    manifest: true,
    target: 'esnext',
    minify: 'esbuild' as const,
    cssMinify: true,
    cssCodeSplit: true,
    modulePreload: true,
    sourcemap: false,
    chunkSizeWarningLimit: 1000,
    commonjsOptions: {
      transformMixedEsModules: true,
    },
    rollupOptions: {
      output: {
        entryFileNames: 'assets/[name]-[hash].js',
        chunkFileNames: 'assets/[name]-[hash].js',
        assetFileNames: 'assets/[name]-[hash].[ext]',
        manualChunks(id: string): string | undefined {
          if (/node_modules\/(react|react-dom|@tanstack\/react-router|zustand)\//.test(id)) {
            return 'react-vendor';
          }
          if (/node_modules\/(motion|lucide-react)\//.test(id)) {
            return 'ui-vendor';
          }
          return undefined;
        },
      },
    },
  },
  optimizeDeps: {
    include: ['react', 'react-dom', 'zustand', 'motion', 'lucide-react'],
    exclude: ['@voxire/menu', '@voxire/ui'],
  },
}));
