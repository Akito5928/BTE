// Draws a frame of Braille cells onto a canvas.
//
// Every dot is drawn as a small anti-aliased disc straight into an RGBA
// buffer, so the picture does not depend on which fonts the browser has
// (many systems lack good Braille glyphs) and is fast: no per-cell text calls.

import type { Frame } from "./engine";
import type { DisplaySettings } from "./settings";
import { parseHexColor } from "./settings";

/** Position of each dot (bit 0..7) as [column, row] inside a Braille cell. */
export const DOT_POSITIONS: ReadonlyArray<readonly [number, number]> = [
  [0, 0], // bit 0x01: dot 1
  [0, 1], // 0x02: dot 2
  [0, 2], // 0x04: dot 3
  [1, 0], // 0x08: dot 4
  [1, 1], // 0x10: dot 5
  [1, 2], // 0x20: dot 6
  [0, 3], // 0x40: dot 7
  [1, 3], // 0x80: dot 8
];

/** Canvases larger than this many pixels get a smaller dot pitch. */
export const MAX_CANVAS_PIXELS = 16_000_000;

export function canvasSize(cols: number, rows: number, pitch: number): { width: number; height: number } {
  return { width: cols * 2 * pitch, height: rows * 4 * pitch };
}

/** Largest pitch (<= requested) whose canvas stays within the pixel budget. */
export function effectivePitch(cols: number, rows: number, pitch: number, maxPixels = MAX_CANVAS_PIXELS): number {
  let p = Math.max(1, Math.floor(pitch));
  while (p > 1) {
    const { width, height } = canvasSize(cols, rows, p);
    if (width * height <= maxPixels) break;
    p--;
  }
  return p;
}

const coverageCache = new Map<number, Uint8Array>();

/** Anti-aliased disc coverage (0..255) for a `d` x `d` pixel dot (solid when d <= 2). */
export function dotCoverage(d: number): Uint8Array {
  let table = coverageCache.get(d);
  if (table) return table;
  table = new Uint8Array(d * d);
  if (d <= 2) {
    // Too small for a round shape: a solid square keeps the dot bright.
    table.fill(255);
    coverageCache.set(d, table);
    return table;
  }
  const samples = 4;
  const r = d / 2;
  for (let y = 0; y < d; y++) {
    for (let x = 0; x < d; x++) {
      let hit = 0;
      for (let sy = 0; sy < samples; sy++) {
        for (let sx = 0; sx < samples; sx++) {
          const px = x + (sx + 0.5) / samples - r;
          const py = y + (sy + 0.5) / samples - r;
          if (px * px + py * py <= r * r) hit++;
        }
      }
      table[y * d + x] = Math.round((hit / (samples * samples)) * 255);
    }
  }
  coverageCache.set(d, table);
  return table;
}

export interface PaintResult {
  width: number;
  height: number;
  /** RGBA pixels, row-major. Reused between calls when the size is unchanged. */
  data: Uint8ClampedArray;
}

const UNLIT_STRENGTH = 0.09;

/**
 * Paints `frame` into an RGBA buffer.
 * @param background `#rrggbb` colour of the canvas
 * @param reuse a previous result to recycle its buffer
 */
export function paintCells(
  frame: Pick<Frame, "cols" | "rows" | "cells">,
  display: DisplaySettings,
  background: string,
  reuse?: PaintResult,
): PaintResult {
  const pitch = effectivePitch(frame.cols, frame.rows, display.pitch);
  const { width, height } = canvasSize(frame.cols, frame.rows, pitch);
  const data =
    reuse && reuse.width === width && reuse.height === height
      ? reuse.data
      : new Uint8ClampedArray(width * height * 4);

  const [br, bg, bb] = parseHexColor(background);
  // Fill with the background (one 32-bit write per pixel).
  const littleEndian = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;
  const packed = littleEndian
    ? ((255 << 24) | (bb << 16) | (bg << 8) | br) >>> 0
    : ((br << 24) | (bg << 16) | (bb << 8) | 255) >>> 0;
  new Uint32Array(data.buffer, data.byteOffset, width * height).fill(packed);

  const d = Math.max(1, pitch - 1);
  const offset = Math.floor((pitch - d) / 2);
  const coverage = dotCoverage(d);
  const { cols, rows, cells } = frame;

  const unlit: [number, number, number] = [
    Math.round(br + (255 - br) * UNLIT_STRENGTH),
    Math.round(bg + (255 - bg) * UNLIT_STRENGTH),
    Math.round(bb + (255 - bb) * UNLIT_STRENGTH),
  ];

  const drawDot = (x0: number, y0: number, r: number, g: number, b: number): void => {
    for (let y = 0; y < d; y++) {
      let i = ((y0 + y) * width + x0) * 4;
      for (let x = 0; x < d; x++, i += 4) {
        const a = coverage[y * d + x]!;
        if (a === 0) continue;
        if (a === 255) {
          data[i] = r;
          data[i + 1] = g;
          data[i + 2] = b;
        } else {
          const k = a / 255;
          data[i] = br + (r - br) * k;
          data[i + 1] = bg + (g - bg) * k;
          data[i + 2] = bb + (b - bb) * k;
        }
      }
    }
  };

  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      const c = (row * cols + col) * 4;
      const mask = cells[c]!;
      if (mask === 0 && !display.showUnlit) continue;
      const r = display.mono ? 255 : cells[c + 1]!;
      const g = display.mono ? 255 : cells[c + 2]!;
      const b = display.mono ? 255 : cells[c + 3]!;
      for (let bit = 0; bit < 8; bit++) {
        const [dx, dy] = DOT_POSITIONS[bit]!;
        const x0 = (col * 2 + dx) * pitch + offset;
        const y0 = (row * 4 + dy) * pitch + offset;
        if (mask & (1 << bit)) drawDot(x0, y0, r, g, b);
        else if (display.showUnlit) drawDot(x0, y0, unlit[0], unlit[1], unlit[2]);
      }
    }
  }
  return { width, height, data };
}

/** Draws a paint result onto a 2D canvas, resizing the canvas if needed. */
export function drawToCanvas(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D, result: PaintResult): void {
  if (canvas.width !== result.width || canvas.height !== result.height) {
    canvas.width = result.width;
    canvas.height = result.height;
  }
  ctx.putImageData(new ImageData(result.data as Uint8ClampedArray<ArrayBuffer>, result.width, result.height), 0, 0);
}
