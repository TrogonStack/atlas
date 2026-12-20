import path from 'node:path';
import { defineConfig, mergeConfig, type UserConfigFnObject } from 'vite';
import studio from './vite.config.ts';

// The CLI inlines both files into a single read-only GitHub artifact.
export default defineConfig((env) =>
  mergeConfig((studio as UserConfigFnObject)(env), {
    publicDir: false,
    define: { 'process.env.NODE_ENV': JSON.stringify('production') },
    build: {
      outDir: 'dist/review',
      cssCodeSplit: false,
      lib: {
        entry: path.resolve(import.meta.dirname, 'src/review-main.tsx'),
        formats: ['iife'],
        name: 'AtlasReview',
        fileName: () => 'review.js',
        cssFileName: 'review',
      },
      rolldownOptions: { output: { codeSplitting: false } },
    },
  }),
);
