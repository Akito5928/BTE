import { defineConfig } from "vitest/config";

// Relative base so the site works from any sub-path (GitHub Pages serves it
// from /<repository>/).
export default defineConfig({
  base: "./",
  build: {
    target: "es2022",
    sourcemap: true,
    assetsInlineLimit: 0,
  },
  worker: { format: "es" },
  test: {
    environment: "node",
    include: ["tests/**/*.test.ts"],
  },
});
