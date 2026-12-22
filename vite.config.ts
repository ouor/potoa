import { svelte } from "@sveltejs/vite-plugin-svelte";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";
import { mockPictures } from "./tools/mock-pictures.ts";

const root = fileURLToPath(new URL("./", import.meta.url)).replaceAll("\\", "/");

export default defineConfig({
  plugins: [svelte(), mockPictures()],
  resolve: {
    alias: { $lib: fileURLToPath(new URL("./src/lib", import.meta.url)) },
    // Svelte's browser build, also under vitest.
    conditions: process.env.VITEST ? ["browser"] : undefined,
  },
  clearScreen: false,
  server: {
    host: "localhost",
    port: 1420,
    strictPort: true,
    // From this folder on: worktrees are themselves inside a `.local` folder.
    watch: { ignored: [`${root}{target,crates,src-tauri,external,docs,test,.local}/**`] },
  },
  // WebView2 is always a current Chromium.
  build: { target: "chrome120", assetsInlineLimit: 0 },
  test: { environment: "jsdom", include: ["src/**/*.test.ts"] },
});
