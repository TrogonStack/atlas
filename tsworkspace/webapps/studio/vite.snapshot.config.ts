// Builds the runtime a saved board embeds: one script and one stylesheet
// with fixed names, so Studio can fetch and inline them. The output lands in
// public/ so the production build serves it.
import path from 'node:path';
import { defineConfig, mergeConfig, type UserConfigFnObject } from 'vite';
import studio from './vite.config.ts';

// Modules a saved board never runs, swapped for stubs by resolved path.
const STUBS: [RegExp, string][] = [
  [/\/src\/lib\/rpc(\.ts)?$/, path.resolve(import.meta.dirname, 'src/lib/rpc.snapshot.ts')],
  [/\/src\/lib\/realtime(\.ts)?$/, path.resolve(import.meta.dirname, 'src/lib/realtime.snapshot.ts')],
  [/\/src\/lib\/export-html(\.ts)?$/, path.resolve(import.meta.dirname, 'src/lib/export-html.snapshot.ts')],
  // The 3D views pull in three.js, about 580 kB, and a saved board does not offer them.
  [
    /\/src\/components\/canvas\/ThreeView(\.tsx)?$/,
    path.resolve(import.meta.dirname, 'src/components/canvas/ThreeView.snapshot.tsx'),
  ],
];

export default defineConfig((env) =>
  mergeConfig((studio as UserConfigFnObject)(env), {
    publicDir: false,
    plugins: [
      {
        name: 'snapshot-stubs',
        enforce: 'pre',
        // The alias plugin resolves @ imports first. Resolve relative imports from their owner.
        resolveId(id, importer) {
          const file = importer && id.startsWith('.') ? path.resolve(path.dirname(importer), id) : id;
          return STUBS.find(([pattern]) => pattern.test(file))?.[1];
        },
      },
    ],
    build: {
      outDir: 'public/snapshot',
      emptyOutDir: true,
      cssCodeSplit: false,
      // The whole board runtime is one file on purpose; it is inlined, not fetched in parts.
      chunkSizeWarningLimit: 2048,
      assetsInlineLimit: () => true,
      rolldownOptions: {
        input: path.resolve(import.meta.dirname, 'snapshot.html'),
        output: {
          codeSplitting: false,
          entryFileNames: 'runtime.js',
          assetFileNames: 'runtime[extname]',
        },
      },
    },
  }),
);
