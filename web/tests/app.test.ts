// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { App, type AppDeps } from "../src/app";
import type { Plan } from "../src/engine";
import { DEFAULT_SETTINGS, type KeyValueStore } from "../src/settings";
import { createTestEngine, fixtureBytes } from "./helpers";
import type { WasmEngine } from "../src/wasm-engine";

const here = dirname(fileURLToPath(import.meta.url));

// ---- environment shims -------------------------------------------------

class FakeImageData {
  constructor(
    public data: Uint8ClampedArray,
    public width: number,
    public height: number,
  ) {}
}
const putImageData = vi.fn();

beforeAll(() => {
  (globalThis as unknown as { ImageData: unknown }).ImageData = FakeImageData;
  HTMLCanvasElement.prototype.getContext = function () {
    return { putImageData } as unknown as CanvasRenderingContext2D;
  } as never;
  if (!Blob.prototype.arrayBuffer) {
    Blob.prototype.arrayBuffer = function (this: Blob) {
      return new Promise<ArrayBuffer>((resolve, reject) => {
        const r = new FileReader();
        r.onload = () => resolve(r.result as ArrayBuffer);
        r.onerror = () => reject(r.error);
        r.readAsArrayBuffer(this);
      });
    };
  }
});

function mountDom(): void {
  const html = readFileSync(join(here, "..", "index.html"), "utf8");
  const body = html.slice(html.indexOf("<body>") + 6, html.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");
  document.body.innerHTML = body;
}

class Raf {
  private q = new Map<number, (t: number) => void>();
  private id = 0;
  raf = (cb: (t: number) => void) => {
    this.q.set(++this.id, cb);
    return this.id;
  };
  caf = (h: number) => void this.q.delete(h);
  step(t: number) {
    const cbs = [...this.q.values()];
    this.q.clear();
    for (const cb of cbs) cb(t);
  }
  get pending() {
    return this.q.size;
  }
}

class MemoryStore implements KeyValueStore {
  data = new Map<string, string>();
  getItem(k: string) {
    return this.data.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.data.set(k, v);
  }
}

const file = (name: string, type = "", bytes: ArrayBuffer | string = fixtureBytes("testsrc.png")) =>
  new File([bytes], name, { type });
const fixtureFile = (name: string, type: string) => file(name, type, fixtureBytes(name));

interface Harness {
  app: App;
  engine: WasmEngine;
  deps: AppDeps;
  raf: Raf;
  clock: { t: number };
  store: MemoryStore;
  copy: ReturnType<typeof vi.fn>;
  download: ReturnType<typeof vi.fn>;
  revoke: ReturnType<typeof vi.fn>;
  create: ReturnType<typeof vi.fn>;
  decodeBrowserImage: ReturnType<typeof vi.fn>;
  grab: ReturnType<typeof vi.fn>;
}

let h: Harness;

function build(over: Partial<AppDeps> = {}): Harness {
  mountDom();
  const engine = createTestEngine();
  const raf = new Raf();
  const clock = { t: 0 };
  const store = new MemoryStore();
  const copy = vi.fn().mockResolvedValue(undefined);
  const download = vi.fn();
  const revoke = vi.fn();
  const create = vi.fn(() => "blob:video-1");
  const decodeBrowserImage = vi.fn(async () => ({ rgba: new Uint8ClampedArray(16 * 16 * 4).fill(200), width: 16, height: 16 }));
  const grab = vi.fn((_v: HTMLVideoElement, plan: Plan) => ({
    rgba: new Uint8ClampedArray(plan.dotsW * plan.dotsH * 4).map((_, i) => (i % 4 === 3 ? 255 : 200)),
    width: plan.dotsW,
    height: plan.dotsH,
  }));
  const deps: AppDeps = {
    doc: document,
    engine,
    storage: store,
    now: () => clock.t,
    raf: raf.raf,
    caf: raf.caf,
    createObjectURL: create,
    revokeObjectURL: revoke,
    copy,
    download,
    decodeBrowserImage,
    grabVideoFrame: grab,
    fetchSample: async () => fixtureFile("testsrc.png", "image/png"),
    ...over,
  };
  const app = new App(deps);
  return { app, engine, deps, raf, clock, store, copy, download, revoke, create, decodeBrowserImage, grab };
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const change = (id: string, value: string) => {
  const el = $<HTMLInputElement | HTMLSelectElement>(id);
  el.value = value;
  el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
};
const click = (id: string) => $(id).dispatchEvent(new MouseEvent("click", { bubbles: true }));
const status = () => $("status").textContent ?? "";
const toast = () => $("toast");

beforeEach(() => {
  putImageData.mockClear();
  h = build();
});
afterEach(() => {
  h.app.dispose();
  document.body.innerHTML = "";
});

// ---- tests ---------------------------------------------------------------

describe("start", () => {
  it("shows the drop zone and no canvas before a file is loaded", () => {
    expect($("dropzone").hidden).toBe(false);
    expect($<HTMLCanvasElement>("preview").hidden).toBe(true);
    expect($("transport").hidden).toBe(true);
    expect(status()).toBe("No file loaded");
  });

  it("fills the controls from the default settings", () => {
    expect($<HTMLSelectElement>("mode").value).toBe("adaptive");
    expect($<HTMLInputElement>("threshold").value).toBe("0.5");
    expect($("threshold-out").textContent).toBe("0.50");
    expect($<HTMLInputElement>("cols").max).toBe("400");
    expect($<HTMLInputElement>("background").value).toBe("#000000");
  });

  it("restores saved settings", () => {
    h.app.dispose();
    const store = new MemoryStore();
    const saved = structuredClone(DEFAULT_SETTINGS);
    saved.render.mode = "solid";
    saved.render.cols = 90;
    saved.display.pitch = 6;
    store.setItem("bte-web:settings:v1", JSON.stringify(saved));
    h = build({ storage: store });
    expect($<HTMLSelectElement>("mode").value).toBe("solid");
    expect($<HTMLInputElement>("cols").value).toBe("90");
    expect($("pitch-out").textContent).toBe("6px");
  });
});

describe("images", () => {
  it("loads, renders and paints a PNG", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    expect($("dropzone").hidden).toBe(true);
    expect($<HTMLCanvasElement>("preview").hidden).toBe(false);
    expect($("transport").hidden).toBe(true);
    expect(status()).toContain("testsrc.png");
    expect(status()).toContain("160×120");
    expect(putImageData).toHaveBeenCalled();
    const canvas = $<HTMLCanvasElement>("preview");
    expect(canvas.width % 8).toBe(0); // 2 dots * pitch 4 per cell
    expect(canvas.height % 16).toBe(0);
    expect(document.title).toContain("testsrc.png");
  });

  it("the canvas size follows columns, rows, fit and dot size", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    change("cols", "40");
    change("rows", "30");
    await h.app.whenIdle();
    const canvas = $<HTMLCanvasElement>("preview");
    const cellsWide = canvas.width / 8;
    expect(cellsWide).toBeLessThanOrEqual(40);
    // 160x120 is 4:3; with square dots that is 80 dot columns => 40 cells wide, 15 rows
    expect(cellsWide).toBe(40);
    expect(canvas.height / 16).toBe(15);
    change("pitch", "2");
    expect(canvas.width).toBe(40 * 2 * 2); // display change repaints at the new pitch
  });

  it("re-renders with the engine when render settings change, and only repaints for display changes", async () => {
    await h.app.openFile(fixtureFile("photo.jpg", "image/jpeg"));
    await h.app.whenIdle();
    const render = vi.spyOn(h.engine, "renderFrame");
    const before = putImageData.mock.calls.length;
    change("mode", "edge");
    await h.app.whenIdle();
    expect(render).toHaveBeenCalledTimes(1);
    expect(putImageData.mock.calls.length).toBe(before + 1);

    change("pitch", "6");
    change("display-color", "mono");
    $<HTMLInputElement>("show-unlit").checked = true;
    $("show-unlit").dispatchEvent(new Event("change", { bubbles: true }));
    await h.app.whenIdle();
    expect(render).toHaveBeenCalledTimes(1); // no engine work
    expect(putImageData.mock.calls.length).toBe(before + 4);
  });

  it("coalesces rapid slider changes into few renders", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    const render = vi.spyOn(h.engine, "renderFrame");
    for (let i = 0; i <= 20; i++) change("threshold", String(i / 20));
    await h.app.whenIdle();
    expect(render.mock.calls.length).toBeLessThanOrEqual(3);
    expect(render.mock.calls.length).toBeGreaterThanOrEqual(1);
  });

  it("persists settings and sends the right values to the engine", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    const set = vi.spyOn(h.engine, "setSettings");
    change("mode", "luminance");
    change("dither", "floyd-steinberg");
    change("fit", "cover");
    change("scale-filter", "nearest");
    change("contrast", "1.5");
    change("brightness", "-0.25");
    change("threshold", "0.35");
    change("background", "#102030");
    await h.app.whenIdle();
    const last = set.mock.calls.at(-1)![0];
    expect(last).toMatchObject({
      mode: "luminance", dither: "floyd-steinberg", fit: "cover", scaleFilter: "nearest",
      contrast: 1.5, brightness: -0.25, threshold: 0.35, background: "#102030",
    });
    const saved = JSON.parse(h.store.data.get("bte-web:settings:v1")!);
    expect(saved.render.mode).toBe("luminance");
    expect(saved.render.background).toBe("#102030");
  });

  it("size presets and reset", async () => {
    document.querySelector<HTMLButtonElement>('[data-preset="80x24"]')!.click();
    expect($<HTMLInputElement>("cols").value).toBe("80");
    expect($<HTMLInputElement>("rows").value).toBe("24");
    change("mode", "edge");
    click("btn-reset");
    expect($<HTMLSelectElement>("mode").value).toBe("adaptive");
    expect($<HTMLInputElement>("cols").value).toBe(String(DEFAULT_SETTINGS.render.cols));
  });

  it("opens browser-decoded formats (AVIF, SVG, ...) through the core renderer", async () => {
    await h.app.openFile(file("pic.avif", "image/avif", "not-parsed-by-wasm"));
    await h.app.whenIdle();
    expect(h.decodeBrowserImage).toHaveBeenCalledOnce();
    expect(status()).toContain("16×16");
    expect(putImageData).toHaveBeenCalled();
  });

  it("rejects unsupported and oversized files with a message", async () => {
    await h.app.openFile(file("notes.txt", "text/plain", "hello"));
    expect(toast().hidden).toBe(false);
    expect(toast().classList.contains("error")).toBe(true);
    expect(toast().textContent).toContain("not a supported file");
    expect($("dropzone").hidden).toBe(false);

    const big = fixtureFile("testsrc.png", "image/png");
    Object.defineProperty(big, "size", { value: 101 * 1024 * 1024 });
    await h.app.openFile(big);
    expect(toast().textContent).toContain("too large");
    expect($("dropzone").hidden).toBe(false);
  });

  it("reports decode errors from the engine", async () => {
    await h.app.openFile(file("broken.png", "image/png", fixtureBytes("testsrc.png").slice(0, 60)));
    expect(toast().classList.contains("error")).toBe(true);
    expect($("dropzone").hidden).toBe(false);
  });

  it("opening a second file replaces the first", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    await h.app.openFile(fixtureFile("photo.jpg", "image/jpeg"));
    await h.app.whenIdle();
    expect(status()).toContain("photo.jpg");
    expect(status()).not.toContain("testsrc.png");
  });

  it("drag and drop and paste open files", async () => {
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(drop, "dataTransfer", { value: { files: [fixtureFile("testsrc.png", "image/png")], types: ["Files"] } });
    document.dispatchEvent(drop);
    await vi.waitFor(() => expect(status()).toContain("testsrc.png"));
    const paste = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(paste, "clipboardData", { value: { files: [fixtureFile("photo.jpg", "image/jpeg")] } });
    document.dispatchEvent(paste);
    await vi.waitFor(() => expect(status()).toContain("photo.jpg"));
  });

  it("shows the drop overlay while a file is dragged over the page", () => {
    const over = new Event("dragenter", { bubbles: true, cancelable: true });
    Object.defineProperty(over, "dataTransfer", { value: { types: ["Files"] } });
    document.dispatchEvent(over);
    expect($("drop-overlay").hidden).toBe(false);
    document.dispatchEvent(new Event("dragleave", { bubbles: true }));
    expect($("drop-overlay").hidden).toBe(true);
  });
});

describe("copy and export", () => {
  beforeEach(async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
  });

  it("Copy Braille copies the Braille text of the displayed frame", async () => {
    click("btn-copy");
    await vi.waitFor(() => expect(h.copy).toHaveBeenCalled());
    const text = h.copy.mock.calls[0]![0] as string;
    expect(/[\u2801-\u28ff]/.test(text)).toBe(true);
    expect(text).not.toContain("\x1b");
    expect(text).toBe(await h.engine.exportText(false));
    const canvas = $<HTMLCanvasElement>("preview");
    expect(text.split("\n").length - 1).toBe(canvas.height / 16); // as many lines as rows on screen
    expect(toast().textContent).toContain("Copied");
  });

  it("the blank-cell option switches spaces to U+2800", async () => {
    $<HTMLInputElement>("blank-braille").checked = true;
    $("blank-braille").dispatchEvent(new Event("change", { bubbles: true }));
    await h.app.copyBraille();
    const text = h.copy.mock.calls[0]![0] as string;
    expect(text).toBe(await h.engine.exportText(true));
    const widths = new Set(text.split("\n").filter(Boolean).map((l) => [...l].length));
    expect(widths.size).toBe(1);
  });

  it("Copy with color copies ANSI escape sequences at the chosen depth", async () => {
    await h.app.copyWithColor();
    expect(h.copy.mock.calls[0]![0]).toContain("\x1b[38;2;");
    change("ansi-depth", "256");
    await h.app.copyWithColor();
    expect(h.copy.mock.calls[1]![0]).toContain("\x1b[38;5;");
    change("ansi-depth", "16");
    await h.app.copyWithColor();
    expect(h.copy.mock.calls[2]![0]).not.toContain("38;");
    expect(h.copy.mock.calls[2]![0]).toContain("\x1b[");
  });

  it("monochrome display exports without colour codes", async () => {
    change("display-color", "mono");
    await h.app.copyWithColor();
    expect(h.copy.mock.calls[0]![0]).not.toContain("\x1b");
    await h.app.downloadHtml();
    const html = h.download.mock.calls[0]![1] as string;
    expect(html).not.toMatch(/color:#(?!ffffff)/);
  });

  it("Download TXT and HTML use the source name and the right content", async () => {
    await h.app.downloadTxt();
    expect(h.download).toHaveBeenLastCalledWith("testsrc-braille.txt", await h.engine.exportText(false), "text/plain");
    await h.app.downloadHtml();
    const [name, html, mime] = h.download.mock.calls.at(-1)!;
    expect(name).toBe("testsrc-braille.html");
    expect(mime).toBe("text/html");
    expect(html).toContain("<!doctype html>");
    expect(html).toContain("<title>testsrc.png</title>");
    expect(html).toContain('<span style="color:#');
  });

  it("exported text equals what is drawn, cell for cell", async () => {
    // The HTML page text must equal the copied text.
    await h.app.copyBraille();
    await h.app.downloadHtml();
    const text = h.copy.mock.calls[0]![0] as string;
    const html = h.download.mock.calls[0]![1] as string;
    const body = html.slice(html.indexOf("<pre>") + 5, html.indexOf("</pre>")).replace(/<[^>]+>/g, "");
    expect(body).toBe(text);
  });

  it("explains itself when nothing is loaded, and reports clipboard failures", async () => {
    h.app.unloadMedia();
    await h.app.copyBraille();
    expect(h.copy).not.toHaveBeenCalled();
    expect(toast().textContent).toContain("Open an image");
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    h.copy.mockRejectedValueOnce(new Error("clipboard denied"));
    await h.app.copyBraille();
    expect(toast().textContent).toContain("clipboard denied");
    expect(toast().classList.contains("error")).toBe(true);
  });
});

describe("GIF", () => {
  beforeEach(async () => {
    await h.app.openFile(fixtureFile("anim.gif", "image/gif"));
    await h.app.whenIdle();
  });

  it("starts playing with transport controls and no audio controls", () => {
    expect($("transport").hidden).toBe(false);
    expect($("audio-controls").hidden).toBe(true);
    expect($("btn-play").textContent).toBe("⏸");
    expect($<HTMLInputElement>("seek").max).toBe("9");
    expect($<HTMLInputElement>("loop").checked).toBe(true); // the file loops forever
    expect(status()).toContain("frame 1/10");
  });

  it("advances frames with the clock", async () => {
    h.clock.t = 16;
    h.raf.step(16); // establishes the start time
    h.clock.t = 400;
    h.raf.step(400);
    await h.app.whenIdle();
    expect(status()).toMatch(/frame [2-9]\/10/);
    expect(Number($<HTMLInputElement>("seek").value)).toBeGreaterThan(0);
  });

  it("pauses, steps and seeks frame by frame", async () => {
    click("btn-play");
    expect($("btn-play").textContent).toBe("▶");
    click("btn-next");
    await h.app.whenIdle();
    expect(status()).toContain("frame 2/10");
    click("btn-prev");
    click("btn-prev");
    await h.app.whenIdle();
    expect(status()).toContain("frame 10/10"); // wraps around
    change("seek", "4");
    await h.app.whenIdle();
    expect(status()).toContain("frame 5/10");
    const before = status();
    h.raf.step(5000); // paused: nothing moves
    await h.app.whenIdle();
    expect(status()).toBe(before);
  });

  it("changes speed and loop mode", async () => {
    change("speed", "2");
    $<HTMLInputElement>("loop").checked = false;
    $("loop").dispatchEvent(new Event("change", { bubbles: true }));
    h.clock.t = 1;
    h.raf.step(1);
    for (let t = 200; t <= 2000; t += 200) {
      h.clock.t = t;
      h.raf.step(t);
    }
    await h.app.whenIdle();
    expect($("btn-play").textContent).toBe("↻"); // ended after one pass
    expect(status()).toContain("frame 10/10");
  });

  it("renders a different picture for each frame", async () => {
    const texts: string[] = [];
    for (const i of [0, 3, 7]) {
      click("btn-play"); // toggles; keep paused after the first click
      change("seek", String(i));
      await h.app.whenIdle();
      texts.push(await h.engine.exportText(false));
    }
    expect(new Set(texts).size).toBeGreaterThan(1);
  });

  it("stops animating when the file is replaced", async () => {
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    expect($("transport").hidden).toBe(true);
    expect(h.raf.pending).toBe(0);
  });
});

describe("video", () => {
  let paused: boolean;
  let time: number;
  let video: HTMLVideoElement;
  let frameCallback: (() => void) | null;

  function stubVideo(withRvfc: boolean) {
    video = $<HTMLVideoElement>("video");
    paused = true;
    time = 0;
    frameCallback = null;
    const def = (name: string, get: () => unknown, set?: (v: unknown) => void) =>
      Object.defineProperty(video, name, { get, set, configurable: true });
    def("videoWidth", () => 320);
    def("videoHeight", () => 180);
    def("readyState", () => 4);
    def("duration", () => 12);
    def("paused", () => paused);
    def("ended", () => false);
    def("currentTime", () => time, (v) => (time = v as number));
    let volume = 1, muted = false, rate = 1, loop = false;
    def("volume", () => volume, (v) => (volume = v as number));
    def("muted", () => muted, (v) => (muted = v as boolean));
    def("playbackRate", () => rate, (v) => (rate = v as number));
    def("loop", () => loop, (v) => (loop = v as boolean));
    video.load = vi.fn(() => queueMicrotask(() => video.dispatchEvent(new Event("loadedmetadata"))));
    video.play = vi.fn(() => {
      paused = false;
      video.dispatchEvent(new Event("play"));
      return Promise.resolve();
    });
    video.pause = vi.fn(() => {
      paused = true;
      video.dispatchEvent(new Event("pause"));
    });
    if (withRvfc) {
      (video as unknown as { requestVideoFrameCallback: unknown }).requestVideoFrameCallback = (cb: () => void) => {
        frameCallback = cb;
        return 1;
      };
      (video as unknown as { cancelVideoFrameCallback: unknown }).cancelVideoFrameCallback = () => {
        frameCallback = null;
      };
    }
  }

  const mp4 = () => file("clip.mp4", "video/mp4", "\0\0\0\x18ftypmp42");

  it("loads, renders the current frame and shows video controls", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    expect(h.create).toHaveBeenCalledOnce();
    expect(video.play).toHaveBeenCalled();
    expect($("transport").hidden).toBe(false);
    expect($("audio-controls").hidden).toBe(false);
    expect(h.grab).toHaveBeenCalled();
    const plan = h.grab.mock.calls[0]![1] as Plan;
    expect(plan.dotsW).toBeGreaterThan(0);
    expect(status()).toContain("clip.mp4");
    expect(status()).toContain("VIDEO");
    expect(putImageData).toHaveBeenCalled();
  });

  it("renders a frame for every presented video frame (requestVideoFrameCallback)", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    const calls = h.grab.mock.calls.length;
    for (let i = 0; i < 5; i++) {
      expect(frameCallback).not.toBeNull();
      frameCallback!();
      await h.app.whenIdle();
    }
    expect(h.grab.mock.calls.length).toBe(calls + 5);
  });

  it("falls back to animation frames without requestVideoFrameCallback, and stops when paused", async () => {
    stubVideo(false);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    expect(h.raf.pending).toBe(1);
    const calls = h.grab.mock.calls.length;
    h.raf.step(16);
    await h.app.whenIdle();
    expect(h.grab.mock.calls.length).toBe(calls + 1);
    expect(h.raf.pending).toBe(1); // still playing: re-armed
    click("btn-play"); // pause
    h.raf.step(32);
    await h.app.whenIdle();
    expect(h.raf.pending).toBe(0); // paused: no busy loop
    click("btn-play"); // play again re-arms
    expect(h.raf.pending).toBe(1);
  });

  it("plays, pauses, seeks, changes speed, loop and volume on the media element", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    click("btn-play");
    expect(video.pause).toHaveBeenCalled();
    click("btn-play");
    change("seek", "7.5");
    expect(video.currentTime).toBe(7.5);
    click("btn-next");
    expect(video.currentTime).toBe(12);
    click("btn-prev");
    expect(video.currentTime).toBe(7);
    change("speed", "1.5");
    expect(video.playbackRate).toBe(1.5);
    $<HTMLInputElement>("loop").checked = true;
    $("loop").dispatchEvent(new Event("change", { bubbles: true }));
    expect(video.loop).toBe(true);
    change("volume", "0.3");
    expect(video.volume).toBe(0.3);
    click("btn-mute");
    expect(video.muted).toBe(true);
    expect($("btn-mute").textContent).toBe("🔇");
    click("btn-mute");
    expect(video.muted).toBe(false);
  });

  it("re-renders after seeking while paused and after settings changes", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    paused = true;
    const calls = h.grab.mock.calls.length;
    video.dispatchEvent(new Event("seeked"));
    await h.app.whenIdle();
    expect(h.grab.mock.calls.length).toBe(calls + 1);
    change("mode", "solid");
    await h.app.whenIdle();
    expect(h.grab.mock.calls.length).toBe(calls + 2);
  });

  it("recomputes the scaling plan when the size or fit changes", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    const first = h.grab.mock.calls.at(-1)![1] as Plan;
    change("fit", "cover");
    await h.app.whenIdle();
    const covered = h.grab.mock.calls.at(-1)![1] as Plan;
    expect(covered.crop).not.toBeNull();
    expect(first.crop).toBeNull();
    change("cols", "30");
    await h.app.whenIdle();
    const smaller = h.grab.mock.calls.at(-1)![1] as Plan;
    expect(smaller.dotsW).toBeLessThan(covered.dotsW);
  });

  it("does not render while an export is running, and exports the shown frame", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    const pending = h.app.copyBraille();
    frameCallback?.(); // a frame arrives during the export
    await pending;
    expect(h.copy).toHaveBeenCalledOnce();
    expect(/[\u2801-\u28ff]/.test(h.copy.mock.calls[0]![0] as string)).toBe(true);
  });

  it("releases the object URL and listeners when the media is replaced or removed", async () => {
    stubVideo(true);
    await h.app.openFile(mp4());
    await h.app.whenIdle();
    await h.app.openFile(fixtureFile("testsrc.png", "image/png"));
    await h.app.whenIdle();
    expect(h.revoke).toHaveBeenCalledWith("blob:video-1");
    expect(video.hasAttribute("src")).toBe(false);
    expect(frameCallback).toBeNull();
    const calls = h.grab.mock.calls.length;
    video.dispatchEvent(new Event("seeked")); // listener must be gone
    await h.app.whenIdle();
    expect(h.grab.mock.calls.length).toBe(calls);
  });

  it("explains videos the browser cannot play", async () => {
    stubVideo(true);
    video.load = vi.fn(() => queueMicrotask(() => video.dispatchEvent(new Event("error"))));
    await h.app.openFile(file("weird.mkv", "video/x-matroska", "\x1aE\xdf\xa3"));
    expect(toast().textContent).toContain("cannot play");
    expect(h.revoke).toHaveBeenCalled();
    expect($("dropzone").hidden).toBe(false);
  });

  it("asks the user to press play when autoplay is blocked", async () => {
    stubVideo(true);
    video.play = vi.fn(() => Promise.reject(new Error("NotAllowedError")));
    await h.app.openFile(mp4());
    expect(toast().textContent).toContain("Press Play");
    expect($("transport").hidden).toBe(false);
  });
});

describe("keyboard", () => {
  const key = (k: string, target: EventTarget = document.body) => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  };

  it("controls playback and copies", async () => {
    await h.app.openFile(fixtureFile("anim.gif", "image/gif"));
    await h.app.whenIdle();
    key(" ");
    expect($("btn-play").textContent).toBe("▶");
    key(" ");
    expect($("btn-play").textContent).toBe("⏸");
    key("]");
    expect($<HTMLSelectElement>("speed").value).toBe("1.25");
    key("[");
    key("[");
    expect($<HTMLSelectElement>("speed").value).toBe("0.75");
    key("l");
    expect($<HTMLInputElement>("loop").checked).toBe(false);
    key("ArrowRight");
    await h.app.whenIdle();
    expect(status()).toContain("frame 2/10");
    key("c");
    await vi.waitFor(() => expect(h.copy).toHaveBeenCalled());
  });

  it("ignores shortcuts while typing in a select", async () => {
    await h.app.openFile(fixtureFile("anim.gif", "image/gif"));
    await h.app.whenIdle();
    key(" ", $("mode"));
    expect($("btn-play").textContent).toBe("⏸");
  });
});

describe("lifecycle", () => {
  it("dispose releases media and the engine", async () => {
    await h.app.openFile(fixtureFile("anim.gif", "image/gif"));
    await h.app.whenIdle();
    h.app.dispose();
    await expect(h.engine.renderFrame(0)).rejects.toThrow(/disposed/);
    expect(h.raf.pending).toBe(0);
  });
});

describe("listeners", () => {
  it("a disposed app no longer reacts to document events", async () => {
    const other = build();
    // Two apps are alive here (h and other) but only one document: dispose the first.
    h.app.dispose();
    await other.app.openFile(fixtureFile("anim.gif", "image/gif"));
    await other.app.whenIdle();
    const keydown = (k: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
    keydown("]");
    expect($<HTMLSelectElement>("speed").value).toBe("1.25"); // handled exactly once
    other.app.dispose();
    const before = $<HTMLSelectElement>("speed").value;
    keydown("]");
    expect($<HTMLSelectElement>("speed").value).toBe(before);
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(drop, "dataTransfer", { value: { files: [fixtureFile("testsrc.png", "image/png")], types: ["Files"] } });
    document.dispatchEvent(drop);
    expect(drop.defaultPrevented).toBe(false); // nobody is listening any more
  });
});
