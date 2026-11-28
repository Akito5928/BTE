import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { WasmEngine } from "../src/wasm-engine";
import { baseRender, createTestEngine, fixtureBytes, loadWasm } from "./helpers";

let engine: WasmEngine;
beforeEach(() => {
  engine = createTestEngine();
});
afterEach(() => engine.dispose());

describe("loading", () => {
  it("reports image information", async () => {
    const info = await engine.load(fixtureBytes("testsrc.png"));
    expect(info).toMatchObject({ kind: "image", width: 160, height: 120, frames: 1, animated: false });
  });

  it("reads JPEG", async () => {
    const info = await engine.load(fixtureBytes("photo.jpg"));
    expect(info).toMatchObject({ kind: "image", width: 200, height: 150 });
  });

  it("reports GIF frames, timing and looping", async () => {
    const info = await engine.load(fixtureBytes("anim.gif"));
    expect(info.kind).toBe("gif");
    expect(info.animated).toBe(true);
    expect(info.frames).toBe(10);
    expect(info.durations).toHaveLength(10);
    expect(info.durations.every((d) => Math.abs(d - 0.1) < 1e-9)).toBe(true);
    expect(info.total).toBeCloseTo(1.0, 9);
    expect(info.loopCount).toBe(0); // ffmpeg writes "loop forever"
  });

  it("accepts pixels decoded by the browser", async () => {
    const rgba = new Uint8ClampedArray(8 * 8 * 4).fill(255);
    const info = await engine.loadRgba(rgba, 8, 8);
    expect(info).toMatchObject({ kind: "image", width: 8, height: 8 });
    await engine.setSettings(baseRender({ cols: 4, rows: 2 }));
    const frame = await engine.renderFrame(0);
    expect(frame.cells).toHaveLength(frame.cols * frame.rows * 4);
  });

  it("rejects videos, text and truncated files with readable messages", async () => {
    await expect(engine.load(new TextEncoder().encode("hello world").buffer as ArrayBuffer)).rejects.toThrow();
    const mp4 = new Uint8Array([0, 0, 0, 0x18, 0x66, 0x74, 0x79, 0x70, 0x6d, 0x70, 0x34, 0x32, 0, 0, 0, 0]);
    await expect(engine.load(mp4.buffer as ArrayBuffer)).rejects.toThrow(/videos are played by the browser/);
    const png = new Uint8Array(fixtureBytes("testsrc.png"));
    await expect(engine.load(png.slice(0, 100).buffer as ArrayBuffer)).rejects.toThrow();
    await expect(engine.renderFrame(0)).rejects.toThrow(/no image loaded/);
  });

  it("validates browser-decoded pixel buffers", async () => {
    await expect(engine.loadRgba(new Uint8ClampedArray(15), 2, 2)).rejects.toThrow(/RGBA/);
  });
});

describe("settings", () => {
  it("rejects out-of-range values and keeps working with the previous ones", async () => {
    await engine.load(fixtureBytes("testsrc.png"));
    await engine.setSettings(baseRender());
    const before = await engine.renderFrame(0);
    for (const bad of [
      baseRender({ threshold: 2 }),
      baseRender({ cols: 0 }),
      baseRender({ rows: 501 }),
      baseRender({ contrast: 9 }),
      baseRender({ brightness: -2 }),
      baseRender({ background: "red" }),
      baseRender({ mode: "nope" as never }),
    ]) {
      await expect(engine.setSettings(bad)).rejects.toThrow();
    }
    const after = await engine.renderFrame(0);
    expect(Array.from(after.cells)).toEqual(Array.from(before.cells));
  });

  it("every setting changes or preserves the picture as expected", async () => {
    await engine.load(fixtureBytes("photo.jpg"));
    const render = async (over: Parameters<typeof baseRender>[0]) => {
      await engine.setSettings(baseRender(over));
      return Array.from((await engine.renderFrame(0)).cells).join(",");
    };
    const normal = await render({});
    expect(await render({})).toBe(normal);
    for (const over of [
      { mode: "edge" as const },
      { mode: "solid" as const },
      { dither: "ordered" as const, mode: "luminance" as const },
      { brightness: 0.4 },
      { contrast: 2 },
      { threshold: 0.2, mode: "luminance" as const },
    ]) {
      expect(await render(over), JSON.stringify(over)).not.toBe(normal);
    }
  });
});

describe("rendering", () => {
  it("returns four bytes per cell", async () => {
    await engine.load(fixtureBytes("testsrc.png"));
    await engine.setSettings(baseRender({ cols: 20, rows: 8 }));
    const f = await engine.renderFrame(0);
    expect(f.cols).toBeLessThanOrEqual(20);
    expect(f.rows).toBeLessThanOrEqual(8);
    expect(f.cells).toBeInstanceOf(Uint8Array);
    expect(f.cells.length).toBe(f.cols * f.rows * 4);
    expect(f.cells.some((v) => v !== 0)).toBe(true);
  });

  it("renders every GIF frame and clamps the index", async () => {
    await engine.load(fixtureBytes("anim.gif"));
    await engine.setSettings(baseRender({ cols: 30, rows: 10 }));
    const a = Array.from((await engine.renderFrame(0)).cells).join(",");
    const b = Array.from((await engine.renderFrame(5)).cells).join(",");
    expect(a).not.toBe(b);
    const last = Array.from((await engine.renderFrame(9)).cells).join(",");
    expect(Array.from((await engine.renderFrame(1234)).cells).join(",")).toBe(last);
  });

  it("plans video scaling with the same rules as the terminal player", async () => {
    await engine.setSettings(baseRender({ cols: 48, rows: 24, fit: "cover" }));
    expect(await engine.plan(1600, 900)).toEqual({ dotsW: 96, dotsH: 96, crop: [350, 0, 900, 900] });
    await engine.setSettings(baseRender({ cols: 80, rows: 24, fit: "contain" }));
    expect(await engine.plan(1920, 1080)).toEqual({ dotsW: 160, dotsH: 90, crop: null });
    await engine.setSettings(baseRender({ cols: 80, rows: 24, fit: "fill" }));
    expect(await engine.plan(1920, 1080)).toEqual({ dotsW: 160, dotsH: 96, crop: null });
  });

  it("renders pre-scaled video frames and validates their size", async () => {
    await engine.setSettings(baseRender({ cols: 30, rows: 10 }));
    const plan = await engine.plan(640, 360);
    const rgba = new Uint8ClampedArray(plan.dotsW * plan.dotsH * 4);
    for (let i = 0; i < rgba.length; i += 4) {
      rgba[i] = 200;
      rgba[i + 1] = 120;
      rgba[i + 2] = 40;
      rgba[i + 3] = 255;
    }
    const f = await engine.renderRgba(rgba, plan.dotsW, plan.dotsH);
    expect(f.cols).toBe(Math.ceil(plan.dotsW / 2));
    expect(f.rows).toBe(Math.ceil(plan.dotsH / 4));
    await expect(engine.renderRgba(new Uint8ClampedArray(10), 4, 4)).rejects.toThrow(/RGBA/);
  });
});

describe("export", () => {
  it("requires a rendered frame", async () => {
    await expect(engine.exportText(false)).rejects.toThrow(/nothing has been rendered/);
    await expect(engine.exportAnsi("truecolor")).rejects.toThrow();
    await expect(engine.exportHtml("x", false)).rejects.toThrow();
  });

  it("exports the frame that was rendered", async () => {
    await engine.load(fixtureBytes("testsrc.png"));
    await engine.setSettings(baseRender({ cols: 24, rows: 8 }));
    const f = await engine.renderFrame(0);
    const text = await engine.exportText(false);
    expect(text.split("\n").length - 1).toBe(f.rows);
    expect(/[\u2801-\u28ff]/.test(text)).toBe(true);
    expect(text).not.toContain("\x1b");

    const padded = await engine.exportText(true);
    for (const line of padded.split("\n").filter(Boolean)) expect([...line].length).toBe(f.cols);

    const ansi = await engine.exportAnsi("truecolor");
    expect(ansi).toContain("\x1b[38;2;");
    expect((await engine.exportAnsi("256")).includes("\x1b[38;5;")).toBe(true);
    expect((await engine.exportAnsi("mono")).includes("\x1b")).toBe(false);
    await expect(engine.exportAnsi("rgb" as never)).rejects.toThrow(/unknown colour depth/);

    const html = await engine.exportHtml("my <pic>", false);
    expect(html.startsWith("<!doctype html>")).toBe(true);
    expect(html).toContain("<title>my &lt;pic&gt;</title>");
    expect(html).toContain('<span style="color:#');
    const mono = await engine.exportHtml("m", true);
    expect(mono).not.toMatch(/color:#(?!ffffff)/);
  });

  it("the HTML text matches the Braille text", async () => {
    await engine.load(fixtureBytes("photo.jpg"));
    await engine.setSettings(baseRender({ cols: 30, rows: 10 }));
    await engine.renderFrame(0);
    const text = await engine.exportText(false);
    const html = await engine.exportHtml("t", false);
    const body = html.slice(html.indexOf("<pre>") + 5, html.indexOf("</pre>"));
    const stripped = body.replace(/<[^>]+>/g, "");
    expect(stripped).toBe(text);
  });
});

describe("resources", () => {
  it("clear() drops the media; dispose() makes the engine unusable", async () => {
    await engine.load(fixtureBytes("testsrc.png"));
    await engine.setSettings(baseRender());
    await engine.renderFrame(0);
    await engine.clear();
    await expect(engine.renderFrame(0)).rejects.toThrow(/no image loaded/);
    await expect(engine.exportText(false)).rejects.toThrow();
    engine.dispose();
    await expect(engine.load(fixtureBytes("testsrc.png"))).rejects.toThrow(/disposed/);
    engine.dispose(); // idempotent
  });

  it("repeated load / render / clear cycles do not leak WebAssembly memory", async () => {
    const exports = loadWasm();
    await engine.setSettings(baseRender({ cols: 60, rows: 20 }));
    const cycle = async () => {
      await engine.load(fixtureBytes("anim.gif"));
      for (let i = 0; i < 10; i++) await engine.renderFrame(i);
      await engine.load(fixtureBytes("photo.jpg"));
      await engine.renderFrame(0);
      await engine.clear();
    };
    for (let i = 0; i < 5; i++) await cycle(); // warm up allocator and caches
    const warm = exports.memory.buffer.byteLength;
    for (let i = 0; i < 60; i++) await cycle();
    expect(exports.memory.buffer.byteLength).toBeLessThanOrEqual(warm * 1.25);
  });

  it("disposing many engines frees their memory", async () => {
    const exports = loadWasm();
    const spin = async () => {
      const e = createTestEngine();
      await e.setSettings(baseRender());
      await e.load(fixtureBytes("photo.jpg"));
      await e.renderFrame(0);
      e.dispose();
    };
    for (let i = 0; i < 5; i++) await spin();
    const warm = exports.memory.buffer.byteLength;
    for (let i = 0; i < 80; i++) await spin();
    expect(exports.memory.buffer.byteLength).toBeLessThanOrEqual(warm * 1.25);
  });
});
