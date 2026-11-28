#!/usr/bin/env node
// Generates the golden files that pin the web renderer to the command-line player.
//
// For every case it runs the real `bte render` binary and stores its output in
// web/tests/golden/<name>.ans together with the case list (cases.json). The web
// tests (web/tests/golden.test.ts) render the same input through WebAssembly and
// require byte-identical output.
//
// Usage:  node scripts/gen-web-golden.mjs [path/to/bte]
// Re-run it (and commit the result) whenever the rendering code changes on purpose.

import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync, readdirSync, unlinkSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const bte = process.argv[2] ?? join(root, "target", "debug", "bte");
const fixtures = join(root, "web", "tests", "fixtures");
const goldenDir = join(root, "web", "tests", "golden");

const base = {
  mode: "adaptive", dither: "none", fit: "contain", scaleFilter: "lanczos3",
  threshold: 0.5, contrast: 1, brightness: 0, cellAspect: 0.5, cols: 48, rows: 16, background: "#000000",
};

const cases = [];
const add = (name, input, settings = {}, extra = {}) =>
  cases.push({ name, input, settings: { ...base, ...settings }, depth: "truecolor", ...extra });

// Every render mode x dithering on a colourful picture.
for (const mode of ["adaptive", "luminance", "edge", "solid"])
  for (const dither of ["none", "ordered", "floyd-steinberg"])
    add(`testsrc-${mode}-${dither}`, "testsrc.png", { mode, dither });

// Fit modes on a canvas whose aspect differs from the picture's.
for (const input of ["testsrc.png", "photo.jpg"])
  for (const fit of ["contain", "cover", "fill"])
    add(`${input.split(".")[0]}-fit-${fit}`, input, { fit, cols: 40, rows: 20 });

for (const scaleFilter of ["lanczos3", "triangle", "nearest"])
  add(`testsrc-filter-${scaleFilter}`, "testsrc.png", { scaleFilter, cols: 30, rows: 10 });

add("testsrc-contrast-brightness", "testsrc.png", { contrast: 1.6, brightness: -0.2 });
add("testsrc-bright", "testsrc.png", { contrast: 0.7, brightness: 0.3 });
add("testsrc-threshold-low", "testsrc.png", { threshold: 0.3, mode: "luminance" });
add("testsrc-threshold-high", "testsrc.png", { threshold: 0.7, mode: "luminance" });
add("testsrc-cell-aspect", "testsrc.png", { cellAspect: 0.4 });
add("testsrc-large", "testsrc.png", { cols: 120, rows: 40 });
add("testsrc-tiny", "testsrc.png", { cols: 10, rows: 5 });

// Colour depths of the ANSI export.
for (const depth of ["truecolor", "256", "16", "mono"]) add(`testsrc-depth-${depth}`, "testsrc.png", {}, { depth });

// Transparency over different backgrounds.
for (const background of ["#000000", "#ffffff", "#203040"])
  add(`alpha-bg-${background.slice(1)}`, "alpha.png", { background, cols: 32, rows: 12 });

add("photo-default", "photo.jpg");
add("photo-edge-ordered", "photo.jpg", { mode: "edge", dither: "ordered" });
add("photo-solid-fs", "photo.jpg", { mode: "solid", dither: "floyd-steinberg", threshold: 0.4 });

// GIF frames (frame k starts at k * 0.1 s; ask slightly later to avoid rounding edges).
for (const frame of [0, 3, 9]) add(`gif-frame-${frame}`, "anim.gif", { cols: 40, rows: 15 }, { frame, time: frame * 0.1 + 0.05 });
add("gif-frame-5-edge", "anim.gif", { mode: "edge", cols: 40, rows: 15 }, { frame: 5, time: 0.55 });

mkdirSync(goldenDir, { recursive: true });
for (const f of readdirSync(goldenDir)) if (f.endsWith(".ans")) unlinkSync(join(goldenDir, f));

for (const c of cases) {
  const s = c.settings;
  const args = [
    "render", join(fixtures, c.input),
    "--width", String(s.cols), "--height", String(s.rows),
    "--render", s.mode, "--dither", s.dither, "--fit", s.fit, "--scale-filter", s.scaleFilter,
    `--threshold=${s.threshold}`, `--contrast=${s.contrast}`, `--brightness=${s.brightness}`,
    `--cell-aspect=${s.cellAspect}`, "--background", s.background, "--color", c.depth,
  ];
  if (c.time !== undefined) args.push("--time", String(c.time));
  const out = execFileSync(bte, args, { encoding: "utf8", env: { ...process.env, NO_COLOR: "" } });
  writeFileSync(join(goldenDir, `${c.name}.ans`), out);
}
writeFileSync(join(goldenDir, "cases.json"), JSON.stringify(cases, null, 1) + "\n");
console.log(`wrote ${cases.length} golden files to ${goldenDir}`);
