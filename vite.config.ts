import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { resolve } from "node:path";

export default defineConfig({
  plugins: [svelte()],
  root: "web",
  base: "./",
  build: {
    outDir: resolve(__dirname, "web/dist"),
    emptyOutDir: true,
    rollupOptions: {
      input: {
        index: resolve(__dirname, "web/index.html"),
        settings: resolve(__dirname, "web/settings.html"),
        wizard: resolve(__dirname, "web/wizard.html"),
        creator: resolve(__dirname, "web/creator.html"),
      },
    },
  },
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
  },
});
