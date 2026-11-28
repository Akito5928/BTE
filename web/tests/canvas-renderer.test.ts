import { describe, expect, it } from "vitest";
import {
  DOT_POSITIONS,
  MAX_CANVAS_PIXELS,
  canvasSize,
  dotCoverage,
  effectivePitch,
  paintCells,
} from "../src/canvas-renderer";
import type { DisplaySettings } from "../src/settings";

const display = (over: Partial<DisplaySettings> = {}): DisplaySettings => ({ pitch: 4, mono: false, showUnlit: false, ...over });

function cells(cols: number, rows: number, set: Record<string, [number, number, number, number]>): Uint8Array {
  const out = new Uint8Array(cols * rows * 4);
  for (const [key, v] of Object.entries(set)) {
    const [c, r] = key.split(",").map(Number) as [number, number];
    out.set(v, (r * cols + c) * 4);
  }
  return out;
}

const px = (r: { width: number; data: Uint8ClampedArray }, x: number, y: number) => {
  const i = (y * r.width + x) * 4;
  return [r.data[i]!, r.data[i + 1]!, r.data[i + 2]!, r.data[i + 3]!];
};

describe("geometry", () => {
  it("a cell is 2 dots wide and 4 dots tall", () => {
    expect(canvasSize(10, 5, 4)).toEqual({ width: 80, height: 80 });
    expect(canvasSize(1, 1, 2)).toEqual({ width: 4, height: 8 });
  });

  it("dot positions follow the Braille layout (dots 1-3, 7 left; 4-6, 8 right)", () => {
    expect(DOT_POSITIONS).toEqual([[0, 0], [0, 1], [0, 2], [1, 0], [1, 1], [1, 2], [0, 3], [1, 3]]);
  });

  it("large canvases get a smaller pitch instead of exploding", () => {
    expect(effectivePitch(100, 50, 4)).toBe(4);
    const p = effectivePitch(400, 200, 8);
    const { width, height } = canvasSize(400, 200, p);
    expect(width * height).toBeLessThanOrEqual(MAX_CANVAS_PIXELS);
    expect(p).toBeLessThan(8);
    expect(effectivePitch(10_000, 10_000, 8)).toBe(1);
  });
});

describe("dot coverage", () => {
  it("is a filled disc", () => {
    expect(Array.from(dotCoverage(1))).toEqual([255]);
    expect(Array.from(dotCoverage(2))).toEqual([255, 255, 255, 255]);
    const c = dotCoverage(7);
    expect(c[3 * 7 + 3]).toBe(255); // centre
    expect(c[0]).toBe(0); // corner lies outside the disc
    expect(c[3]).toBeGreaterThan(0); // edge midpoint is covered
    expect(dotCoverage(7)).toBe(c); // cached
  });
});

describe("paintCells", () => {
  it("fills the canvas with the background", () => {
    const r = paintCells({ cols: 2, rows: 1, cells: new Uint8Array(8) }, display(), "#102030");
    expect(r.width).toBe(16);
    expect(r.height).toBe(16);
    for (const [x, y] of [[0, 0], [15, 15], [7, 8]] as const) expect(px(r, x, y)).toEqual([16, 32, 48, 255]);
  });

  it("draws each mask bit at the matching dot position", () => {
    for (let bit = 0; bit < 8; bit++) {
      const r = paintCells({ cols: 1, rows: 1, cells: cells(1, 1, { "0,0": [1 << bit, 255, 0, 0] }) }, display({ pitch: 4 }), "#000000");
      const [dx, dy] = DOT_POSITIONS[bit]!;
      // Dot diameter is pitch-1 = 3 px, offset 0; the centre pixel of the dot is fully lit.
      expect(px(r, dx * 4 + 1, dy * 4 + 1), `bit ${bit}`).toEqual([255, 0, 0, 255]);
      let lit = 0;
      for (let y = 0; y < r.height; y++) for (let x = 0; x < r.width; x++) if (px(r, x, y)[0]! > 200) lit++;
      expect(lit, `bit ${bit} lights one dot only`).toBeLessThanOrEqual(9);
      expect(lit).toBeGreaterThan(0);
    }
  });

  it("a full cell lights all eight dots with the cell colour", () => {
    const r = paintCells({ cols: 1, rows: 1, cells: cells(1, 1, { "0,0": [255, 10, 200, 30] }) }, display(), "#000000");
    for (const [dx, dy] of DOT_POSITIONS) expect(px(r, dx * 4 + 1, dy * 4 + 1)).toEqual([10, 200, 30, 255]);
  });

  it("mono mode draws white and ignores cell colours", () => {
    const r = paintCells({ cols: 1, rows: 1, cells: cells(1, 1, { "0,0": [0x01, 10, 20, 30] }) }, display({ mono: true }), "#000000");
    expect(px(r, 1, 1)).toEqual([255, 255, 255, 255]);
  });

  it("empty cells stay background unless unlit dots are shown", () => {
    const frame = { cols: 1, rows: 1, cells: new Uint8Array(4) };
    expect(px(paintCells(frame, display(), "#000000"), 1, 1)).toEqual([0, 0, 0, 255]);
    const faint = px(paintCells(frame, display({ showUnlit: true }), "#000000"), 1, 1);
    expect(faint[0]).toBeGreaterThan(0);
    expect(faint[0]).toBeLessThan(60);
  });

  it("blends the dot edge with the background", () => {
    const r = paintCells({ cols: 1, rows: 1, cells: cells(1, 1, { "0,0": [0x01, 255, 255, 255] }) }, display({ pitch: 8 }), "#000000");
    const edge = px(r, 0, 0)[0]!; // corner of a 7 px disc
    expect(edge).toBeLessThan(255);
    expect(px(r, 3, 3)[0]).toBe(255);
  });

  it("reuses the pixel buffer when the size is unchanged", () => {
    const frame = { cols: 3, rows: 2, cells: new Uint8Array(24) };
    const a = paintCells(frame, display(), "#000000");
    const b = paintCells(frame, display(), "#ffffff", a);
    expect(b.data).toBe(a.data);
    expect(px(b, 0, 0)).toEqual([255, 255, 255, 255]);
    const c = paintCells({ cols: 4, rows: 2, cells: new Uint8Array(32) }, display(), "#000000", b);
    expect(c.data).not.toBe(b.data);
  });

  it("handles the smallest pitch", () => {
    const r = paintCells({ cols: 1, rows: 1, cells: cells(1, 1, { "0,0": [0x80, 9, 9, 9] }) }, display({ pitch: 2 }), "#000000");
    expect(r.width).toBe(4);
    expect(px(r, 2, 6)).toEqual([9, 9, 9, 255]); // dot 8: column 1, row 3
  });
});
