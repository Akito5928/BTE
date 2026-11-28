// The BTE Web application controller: wires the DOM, the rendering engine and
// the playback sources together. All browser services are injected through
// `AppDeps` so the logic can be tested without a real browser.

import { drawToCanvas, paintCells, type PaintResult } from "./canvas-renderer";
import type { Frame, MediaInfo, Plan, RenderEngine } from "./engine";
import { exportFilename } from "./exporter";
import { formatBytes, formatTime } from "./format";
import { GifPlayer, SPEEDS, loopModeFromFile } from "./gif-player";
import { MAX_IMAGE_FILE_BYTES, classifyFile } from "./media-kind";
import {
  DEFAULT_SETTINGS,
  RANGES,
  SIZE_PRESETS,
  loadSettings,
  saveSettings,
  type AppSettings,
  type KeyValueStore,
} from "./settings";
import { scheduleNextFrame, type Cancel } from "./video-source";

export interface GrabbedFrame {
  rgba: Uint8ClampedArray;
  width: number;
  height: number;
}

export interface AppDeps {
  doc: Document;
  engine: RenderEngine;
  storage: KeyValueStore | null;
  now: () => number;
  raf: (cb: (t: number) => void) => number;
  caf: (handle: number) => void;
  createObjectURL: (blob: Blob) => string;
  revokeObjectURL: (url: string) => void;
  copy: (text: string) => Promise<void>;
  download: (filename: string, text: string, mime: string) => void;
  /** Decodes an image the BTE core cannot read (AVIF, SVG, ...) using the browser. */
  decodeBrowserImage: (file: File) => Promise<GrabbedFrame>;
  /** Scales the current video frame to the plan's dot grid. */
  grabVideoFrame: (video: HTMLVideoElement, plan: Plan) => GrabbedFrame;
  fetchSample: (name: "image" | "gif" | "video") => Promise<File>;
}

type Kind = "image" | "gif" | "video";

interface Loaded {
  kind: Kind;
  name: string;
  width: number;
  height: number;
  info: MediaInfo | null;
}

const $ = <T extends HTMLElement>(doc: Document, id: string): T => {
  const el = doc.getElementById(id);
  if (!el) throw new Error(`missing element #${id}`);
  return el as T;
};

export class App {
  readonly settings: AppSettings;
  private d: AppDeps;
  private doc: Document;

  // Elements
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D | null;
  private video: HTMLVideoElement;
  private dropzone: HTMLElement;
  private transport: HTMLElement;
  private statusEl: HTMLElement;
  private toastEl: HTMLElement;

  // Media state
  private loaded: Loaded | null = null;
  private gif: GifPlayer | null = null;
  private gifIndex = 0;
  private videoUrl: string | null = null;
  private plan: Plan | null = null;
  private loadToken = 0;
  private mediaAbort: AbortController | null = null;
  private cancelVideoFrame: Cancel | null = null;
  private gifRaf: number | null = null;

  // Rendering state
  private settingsVersion = 1;
  private pushedVersion = 0;
  private dirty = false;
  private rendering = false;
  private exporting = false;
  private idleWaiters: Array<() => void> = [];
  private lastFrame: Frame | null = null;
  private paint: PaintResult | undefined;
  private frameMs = 0;
  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private seeking = false;
  private paintCount = 0;
  /** Aborted on dispose: removes every listener attached to the document. */
  private globalAbort = new AbortController();

  constructor(deps: AppDeps) {
    this.d = deps;
    this.doc = deps.doc;
    this.settings = loadSettings(deps.storage);
    this.canvas = $(this.doc, "preview");
    this.ctx = this.canvas.getContext("2d");
    this.video = $(this.doc, "video");
    this.dropzone = $(this.doc, "dropzone");
    this.transport = $(this.doc, "transport");
    this.statusEl = $(this.doc, "status");
    this.toastEl = $(this.doc, "toast");
    this.canvas.hidden = true;
    this.bindSettingsControls();
    this.bindFileControls();
    this.bindTransport();
    this.bindExport();
    this.bindKeyboard();
    this.syncControls();
  }

  // ------------------------------------------------------------ messages

  notify(message: string, kind: "info" | "error" = "info"): void {
    this.toastEl.textContent = message;
    this.toastEl.classList.toggle("error", kind === "error");
    this.toastEl.hidden = false;
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => (this.toastEl.hidden = true), kind === "error" ? 7000 : 2600);
  }

  private fail(error: unknown): void {
    const message = error instanceof Error ? error.message : String(error);
    this.notify(message, "error");
  }

  // ------------------------------------------------------------ settings UI

  private input(id: string): HTMLInputElement {
    return $(this.doc, id);
  }

  private select(id: string): HTMLSelectElement {
    return $(this.doc, id);
  }

  private bindRange(
    id: string,
    range: { min: number; max: number; step: number },
    get: () => number,
    set: (v: number) => void,
    format: (v: number) => string,
    effect: "render" | "display",
  ): () => void {
    const el = this.input(id);
    const out = $<HTMLOutputElement>(this.doc, `${id}-out`);
    el.min = String(range.min);
    el.max = String(range.max);
    el.step = String(range.step);
    const sync = () => {
      el.value = String(get());
      out.textContent = format(get());
    };
    el.addEventListener("input", () => {
      set(Number(el.value));
      out.textContent = format(get());
      this.settingsChanged(effect);
    });
    return sync;
  }

  private syncers: Array<() => void> = [];

  private bindSettingsControls(): void {
    const s = this.settings;
    const r = s.render;
    this.syncers.push(
      this.bindRange("threshold", RANGES.threshold, () => r.threshold, (v) => (r.threshold = v), (v) => v.toFixed(2), "render"),
      this.bindRange("contrast", RANGES.contrast, () => r.contrast, (v) => (r.contrast = v), (v) => v.toFixed(2), "render"),
      this.bindRange("brightness", RANGES.brightness, () => r.brightness, (v) => (r.brightness = v), (v) => v.toFixed(2), "render"),
      this.bindRange("cols", RANGES.cols, () => r.cols, (v) => (r.cols = Math.round(v)), (v) => String(v), "render"),
      this.bindRange("rows", RANGES.rows, () => r.rows, (v) => (r.rows = Math.round(v)), (v) => String(v), "render"),
      this.bindRange("cell-aspect", RANGES.cellAspect, () => r.cellAspect, (v) => (r.cellAspect = v), (v) => v.toFixed(2), "render"),
      this.bindRange("pitch", RANGES.pitch, () => s.display.pitch, (v) => (s.display.pitch = Math.round(v)), (v) => `${v}px`, "display"),
    );

    const bindSelect = <T extends string>(id: string, get: () => T, set: (v: T) => void, effect: "render" | "display" | "export") => {
      const el = this.select(id);
      this.syncers.push(() => (el.value = get()));
      el.addEventListener("change", () => {
        set(el.value as T);
        this.settingsChanged(effect);
      });
    };
    bindSelect("mode", () => r.mode, (v) => (r.mode = v), "render");
    bindSelect("dither", () => r.dither, (v) => (r.dither = v), "render");
    bindSelect("fit", () => r.fit, (v) => (r.fit = v), "render");
    bindSelect("scale-filter", () => r.scaleFilter, (v) => (r.scaleFilter = v), "render");
    bindSelect("ansi-depth", () => s.export.ansiDepth, (v) => (s.export.ansiDepth = v), "export");
    const dc = this.select("display-color");
    this.syncers.push(() => (dc.value = s.display.mono ? "mono" : "color"));
    dc.addEventListener("change", () => {
      s.display.mono = dc.value === "mono";
      this.settingsChanged("display");
    });

    const bg = this.input("background");
    this.syncers.push(() => (bg.value = r.background));
    bg.addEventListener("input", () => {
      r.background = bg.value.toLowerCase();
      this.settingsChanged("render");
    });

    const bindCheck = (id: string, get: () => boolean, set: (v: boolean) => void, effect: "display" | "export") => {
      const el = this.input(id);
      this.syncers.push(() => (el.checked = get()));
      el.addEventListener("change", () => {
        set(el.checked);
        this.settingsChanged(effect);
      });
    };
    bindCheck("show-unlit", () => s.display.showUnlit, (v) => (s.display.showUnlit = v), "display");
    bindCheck("blank-braille", () => s.export.blankBraille, (v) => (s.export.blankBraille = v), "export");

    const showSource = this.input("show-source");
    showSource.addEventListener("change", () => this.video.classList.toggle("pip", showSource.checked));

    for (const btn of this.doc.querySelectorAll<HTMLButtonElement>("[data-preset]")) {
      btn.addEventListener("click", () => {
        const p = SIZE_PRESETS[btn.dataset.preset ?? ""];
        if (!p) return;
        r.cols = p.cols;
        r.rows = p.rows;
        this.syncControls();
        this.settingsChanged("render");
      });
    }
    $(this.doc, "btn-reset").addEventListener("click", () => {
      Object.assign(r, DEFAULT_SETTINGS.render);
      Object.assign(s.display, DEFAULT_SETTINGS.display);
      Object.assign(s.export, DEFAULT_SETTINGS.export);
      this.syncControls();
      this.settingsChanged("render");
      this.notify("Settings reset");
    });
  }

  /** Writes the current settings into all controls. */
  syncControls(): void {
    for (const sync of this.syncers) sync();
    this.updateHints();
  }

  private updateHints(): void {
    const r = this.settings.render;
    $(this.doc, "dither-hint").hidden = !(
      r.dither !== "none" && (this.loaded?.kind === "video" || r.mode === "edge" || r.mode === "solid")
    );
  }

  private settingsChanged(effect: "render" | "display" | "export"): void {
    saveSettings(this.d.storage, this.settings);
    this.updateHints();
    if (effect === "render") {
      this.settingsVersion++;
      this.requestRender();
    } else if (effect === "display") {
      this.repaint();
    }
  }

  // ------------------------------------------------------------ files

  private bindFileControls(): void {
    const doc = this.doc;
    const fileInput = this.input("file-input");
    const open = () => fileInput.click();
    $(doc, "open-btn").addEventListener("click", open);
    $(doc, "open-btn-2").addEventListener("click", open);
    fileInput.addEventListener("change", () => {
      const file = fileInput.files?.[0];
      fileInput.value = "";
      if (file) void this.openFile(file);
    });

    const dialog = $<HTMLDialogElement>(doc, "help-dialog");
    $(doc, "help-btn").addEventListener("click", () => dialog.showModal?.());

    for (const btn of doc.querySelectorAll<HTMLButtonElement>("[data-sample]")) {
      btn.addEventListener("click", async () => {
        try {
          await this.openFile(await this.d.fetchSample(btn.dataset.sample as "image" | "gif" | "video"));
        } catch (e) {
          this.fail(e);
        }
      });
    }

    const { signal } = this.globalAbort;
    const overlay = $(doc, "drop-overlay");
    let depth = 0;
    const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");
    doc.addEventListener(
      "dragenter",
      (e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        depth++;
        overlay.hidden = false;
        doc.body.classList.add("dragging");
      },
      { signal },
    );
    doc.addEventListener("dragover", (e) => void (hasFiles(e) && e.preventDefault()), { signal });
    doc.addEventListener(
      "dragleave",
      () => {
        depth = Math.max(0, depth - 1);
        if (depth === 0) {
          overlay.hidden = true;
          doc.body.classList.remove("dragging");
        }
      },
      { signal },
    );
    doc.addEventListener(
      "drop",
      (e) => {
        e.preventDefault();
        depth = 0;
        overlay.hidden = true;
        doc.body.classList.remove("dragging");
        const file = e.dataTransfer?.files?.[0];
        if (file) void this.openFile(file);
      },
      { signal },
    );
    doc.addEventListener(
      "paste",
      (e) => {
        const file = Array.from(e.clipboardData?.files ?? [])[0];
        if (file) {
          e.preventDefault();
          void this.openFile(file);
        }
      },
      { signal },
    );
  }

  /** Opens an image, GIF or video. Any previously loaded media is released first. */
  async openFile(file: File): Promise<void> {
    const token = ++this.loadToken;
    this.unloadMedia();
    try {
      const header = new Uint8Array(await file.slice(0, 16).arrayBuffer());
      const kind = classifyFile(file.name, file.type, header);
      if (kind === "unsupported") {
        throw new Error(`“${file.name}” is not a supported file. Use an image, GIF or video.`);
      }
      if (kind === "video") {
        await this.loadVideo(file, token);
      } else {
        if (file.size > MAX_IMAGE_FILE_BYTES) {
          throw new Error(`“${file.name}” is too large (${formatBytes(file.size)}); the limit for images is ${formatBytes(MAX_IMAGE_FILE_BYTES)}.`);
        }
        await this.pushSettingsIfNeeded();
        let info: MediaInfo;
        if (kind === "browser-image") {
          const px = await this.d.decodeBrowserImage(file);
          if (token !== this.loadToken) return;
          info = await this.d.engine.loadRgba(px.rgba, px.width, px.height);
        } else {
          const bytes = await file.arrayBuffer();
          if (token !== this.loadToken) return;
          info = await this.d.engine.load(bytes);
        }
        if (token !== this.loadToken) return;
        this.showLoaded(
          { kind: info.animated ? "gif" : "image", name: file.name, width: info.width, height: info.height, info },
          info,
        );
        this.requestRender();
      }
    } catch (e) {
      if (token === this.loadToken) {
        this.unloadMedia();
        this.fail(e);
      }
    }
  }

  private showLoaded(loaded: Loaded, info: MediaInfo | null): void {
    this.loaded = loaded;
    this.dropzone.hidden = true;
    this.canvas.hidden = false;
    this.doc.title = `${loaded.name} - BTE Web`;
    this.updateHints();
    const isGif = loaded.kind === "gif" && info !== null;
    const isVideo = loaded.kind === "video";
    this.transport.hidden = !(isGif || isVideo);
    $(this.doc, "audio-controls").hidden = !isVideo;
    this.input("loop").checked = false;
    if (isGif && info) {
      this.gif = new GifPlayer(info.durations, loopModeFromFile(info.loopCount));
      this.gifIndex = 0;
      this.input("loop").checked = this.gif.loop === "forever";
      this.gif.setSpeed(Number(this.select("speed").value));
      const seek = this.input("seek");
      seek.min = "0";
      seek.max = String(Math.max(0, info.frames - 1));
      seek.step = "1";
      seek.value = "0";
      this.gif.play(this.d.now());
      this.startGifLoop();
      this.updateTransport();
    }
  }

  private async loadVideo(file: File, token: number): Promise<void> {
    const url = this.d.createObjectURL(file);
    this.videoUrl = url;
    const abort = new AbortController();
    this.mediaAbort = abort;
    const { signal } = abort;
    const v = this.video;
    v.loop = false;
    v.muted = false;
    v.volume = Number(this.input("volume").value);
    v.playbackRate = Number(this.select("speed").value);
    try {
      await new Promise<void>((resolve, reject) => {
        v.addEventListener("loadedmetadata", () => resolve(), { once: true, signal });
        v.addEventListener(
          "error",
          () =>
            reject(
              new Error(
                `This browser cannot play “${file.name}”. Try an MP4 (H.264) or WebM file, or convert the video.`,
              ),
            ),
          { once: true, signal },
        );
        signal.addEventListener("abort", () => reject(new Error("cancelled")), { once: true });
        v.src = url;
        v.load();
      });
    } catch (e) {
      if (token !== this.loadToken) return;
      throw e;
    }
    if (token !== this.loadToken) return;

    const info = null;
    this.showLoaded({ kind: "video", name: file.name, width: v.videoWidth, height: v.videoHeight, info }, info);
    this.bindVideoEvents(signal);
    this.input("loop").checked = false;
    const seek = this.input("seek");
    seek.min = "0";
    seek.max = String(Number.isFinite(v.duration) ? v.duration : 0);
    seek.step = "0.01";
    seek.value = "0";
    await this.pushSettingsIfNeeded();
    this.plan = await this.d.engine.plan(v.videoWidth, v.videoHeight);
    if (token !== this.loadToken) return;
    this.armVideoFrames();
    this.requestRender();
    try {
      await v.play();
    } catch {
      this.notify("Press Play to start the video.");
    }
    this.updateTransport();
  }

  private bindVideoEvents(signal: AbortSignal): void {
    const v = this.video;
    const on = (name: string, fn: () => void) => v.addEventListener(name, fn, { signal });
    on("play", () => {
      this.armVideoFrames();
      this.updateTransport();
    });
    on("pause", () => this.updateTransport());
    on("ended", () => this.updateTransport());
    on("timeupdate", () => this.updateTransport());
    on("seeked", () => this.requestRender());
    on("ratechange", () => this.updateTransport());
    on("volumechange", () => this.updateTransport());
    on("error", () => this.fail(new Error("The video stopped because of a playback error.")));
  }

  private armVideoFrames(): void {
    this.cancelVideoFrame?.();
    this.cancelVideoFrame = null;
    if (this.loaded?.kind !== "video") return;
    const v = this.video;
    const tick = () => {
      this.requestRender();
      // requestVideoFrameCallback only fires for new frames, so it can stay
      // armed; the animation-frame fallback must stop while paused.
      if (this.loaded?.kind === "video" && (!v.paused || "requestVideoFrameCallback" in v)) this.armVideoFrames();
    };
    this.cancelVideoFrame = scheduleNextFrame(v, tick, (cb) => this.d.raf(() => cb()), (h) => this.d.caf(h));
  }

  /** Releases everything held for the current media. Safe to call repeatedly. */
  unloadMedia(): void {
    this.cancelVideoFrame?.();
    this.cancelVideoFrame = null;
    if (this.gifRaf !== null) this.d.caf(this.gifRaf);
    this.gifRaf = null;
    this.mediaAbort?.abort();
    this.mediaAbort = null;
    if (this.videoUrl) {
      this.video.pause();
      this.video.removeAttribute("src");
      this.video.load();
      this.d.revokeObjectURL(this.videoUrl);
      this.videoUrl = null;
    }
    this.gif = null;
    this.gifIndex = 0;
    this.plan = null;
    this.loaded = null;
    this.lastFrame = null;
    this.paint = undefined;
    this.dirty = false;
    this.transport.hidden = true;
    this.canvas.hidden = true;
    this.dropzone.hidden = false;
    this.doc.title = "BTE Web - Braille art from images, GIFs and videos";
    this.statusEl.textContent = "No file loaded";
    void this.d.engine.clear().catch(() => undefined);
  }

  // ------------------------------------------------------------ rendering

  private async pushSettingsIfNeeded(): Promise<void> {
    if (this.pushedVersion === this.settingsVersion) return;
    const version = this.settingsVersion;
    await this.d.engine.setSettings({ ...this.settings.render });
    this.pushedVersion = version;
    if (this.loaded?.kind === "video" && this.video.videoWidth > 0) {
      this.plan = await this.d.engine.plan(this.video.videoWidth, this.video.videoHeight);
    }
  }

  /** Asks for a render of the current state. Requests made while a render is running are merged. */
  requestRender(): void {
    if (!this.loaded) return;
    this.dirty = true;
    if (!this.rendering) void this.drain();
  }

  private async drain(): Promise<void> {
    this.rendering = true;
    try {
      while (this.dirty && this.loaded) {
        this.dirty = false;
        try {
          await this.renderOnce();
        } catch (e) {
          this.fail(e);
          break;
        }
      }
    } finally {
      this.rendering = false;
      const waiters = this.idleWaiters;
      this.idleWaiters = [];
      for (const w of waiters) w();
    }
  }

  private idle(): Promise<void> {
    if (!this.rendering && !this.dirty) return Promise.resolve();
    return new Promise((resolve) => this.idleWaiters.push(resolve));
  }

  private async renderOnce(): Promise<void> {
    const loaded = this.loaded;
    if (!loaded) return;
    const started = this.d.now();
    await this.pushSettingsIfNeeded();
    let frame: Frame;
    if (loaded.kind === "video") {
      const v = this.video;
      if (this.exporting || v.readyState < 2 || v.videoWidth === 0) return;
      const plan = this.plan ?? (this.plan = await this.d.engine.plan(v.videoWidth, v.videoHeight));
      const px = this.d.grabVideoFrame(v, plan);
      frame = await this.d.engine.renderRgba(px.rgba, px.width, px.height);
    } else {
      frame = await this.d.engine.renderFrame(loaded.kind === "gif" ? this.gifIndex : 0);
    }
    if (this.loaded !== loaded) return; // unloaded while rendering
    const ms = this.d.now() - started;
    this.frameMs = this.frameMs === 0 ? ms : this.frameMs * 0.8 + ms * 0.2;
    this.lastFrame = frame;
    this.repaint();
    this.updateStatus(frame);
  }

  private repaint(): void {
    if (!this.lastFrame || !this.ctx) return;
    this.paint = paintCells(this.lastFrame, this.settings.display, this.settings.render.background, this.paint);
    drawToCanvas(this.canvas, this.ctx, this.paint);
    // Lets automated browser tests wait for a repaint without polling pixels.
    this.canvas.dataset.paints = String(++this.paintCount);
  }

  private updateStatus(frame: Frame): void {
    const l = this.loaded;
    if (!l) return;
    const parts = [l.name, `${l.width}×${l.height}`, l.kind.toUpperCase()];
    if (l.kind === "gif" && this.gif) parts.push(`frame ${this.gifIndex + 1}/${this.gif.frameCount}`);
    parts.push(`${frame.cols}×${frame.rows} cells`, `${this.frameMs.toFixed(1)} ms`);
    this.statusEl.textContent = parts.join(" · ");
  }

  // ------------------------------------------------------------ transport

  private startGifLoop(): void {
    const step = (t: number) => {
      const gif = this.gif;
      if (!gif) return;
      const r = gif.tick(t);
      if (r.changed) {
        this.gifIndex = r.index;
        this.requestRender();
      }
      if (r.changed || r.ended) this.updateTransport();
      this.gifRaf = this.d.raf(step);
    };
    this.gifRaf = this.d.raf(step);
  }

  private bindTransport(): void {
    const play = $<HTMLButtonElement>(this.doc, "btn-play");
    play.addEventListener("click", () => this.togglePlay());
    $(this.doc, "btn-prev").addEventListener("click", () => this.stepBackward());
    $(this.doc, "btn-next").addEventListener("click", () => this.stepForward());

    const seek = this.input("seek");
    seek.addEventListener("pointerdown", () => (this.seeking = true));
    seek.addEventListener("pointerup", () => (this.seeking = false));
    seek.addEventListener("input", () => {
      const value = Number(seek.value);
      if (this.loaded?.kind === "gif" && this.gif) {
        this.gifIndex = this.gif.seekFrame(value);
        this.requestRender();
      } else if (this.loaded?.kind === "video") {
        this.video.currentTime = value;
      }
      this.updateTransport();
    });

    const speed = this.select("speed");
    speed.addEventListener("change", () => this.setSpeed(Number(speed.value)));
    const loop = this.input("loop");
    loop.addEventListener("change", () => this.setLoop(loop.checked));
    const volume = this.input("volume");
    volume.addEventListener("input", () => {
      this.video.volume = Number(volume.value);
      if (this.video.volume > 0) this.video.muted = false;
    });
    $(this.doc, "btn-mute").addEventListener("click", () => this.toggleMute());
  }

  togglePlay(): void {
    if (this.loaded?.kind === "gif" && this.gif) {
      this.gif.toggle(this.d.now());
      this.updateTransport();
    } else if (this.loaded?.kind === "video") {
      const v = this.video;
      if (v.ended) v.currentTime = 0;
      if (v.paused) void v.play().catch(() => this.notify("The browser blocked playback. Press Play again."));
      else v.pause();
    }
  }

  private stepBackward(): void {
    if (this.gif) {
      this.gifIndex = this.gif.step(-1);
      this.requestRender();
      this.updateTransport();
    } else if (this.loaded?.kind === "video") {
      this.video.currentTime = Math.max(0, this.video.currentTime - 5);
    }
  }

  private stepForward(): void {
    if (this.gif) {
      this.gifIndex = this.gif.step(1);
      this.requestRender();
      this.updateTransport();
    } else if (this.loaded?.kind === "video") {
      this.video.currentTime = Math.min(this.video.duration || Infinity, this.video.currentTime + 5);
    }
  }

  setSpeed(speed: number): void {
    this.select("speed").value = String(speed);
    this.gif?.setSpeed(speed);
    if (this.loaded?.kind === "video") this.video.playbackRate = speed;
  }

  private setLoop(on: boolean): void {
    this.gif?.setLoop(on ? "forever" : "once");
    if (this.loaded?.kind === "video") this.video.loop = on;
    this.input("loop").checked = on;
  }

  private toggleMute(): void {
    this.video.muted = !this.video.muted;
    this.updateTransport();
  }

  private updateTransport(): void {
    const l = this.loaded;
    if (!l) return;
    const play = $<HTMLButtonElement>(this.doc, "btn-play");
    const seek = this.input("seek");
    const label = $(this.doc, "time-label");
    const prev = $(this.doc, "btn-prev");
    const next = $(this.doc, "btn-next");
    if (l.kind === "gif" && this.gif) {
      const g = this.gif;
      play.textContent = g.ended ? "↻" : g.playing ? "⏸" : "▶";
      prev.title = "Previous frame";
      next.title = "Next frame";
      if (!this.seeking) seek.value = String(this.gifIndex);
      label.textContent = `${formatTime(g.time)} / ${formatTime(g.duration)}`;
    } else if (l.kind === "video") {
      const v = this.video;
      play.textContent = v.ended ? "↻" : v.paused ? "▶" : "⏸";
      prev.title = "Back 5 seconds";
      next.title = "Forward 5 seconds";
      if (!this.seeking) seek.value = String(v.currentTime);
      label.textContent = `${formatTime(v.currentTime)} / ${formatTime(v.duration)}`;
      $(this.doc, "btn-mute").textContent = v.muted || v.volume === 0 ? "🔇" : "🔊";
    }
  }

  // ------------------------------------------------------------ export

  private bindExport(): void {
    $(this.doc, "btn-copy").addEventListener("click", () => void this.copyBraille());
    $(this.doc, "btn-copy-color").addEventListener("click", () => void this.copyWithColor());
    $(this.doc, "btn-dl-txt").addEventListener("click", () => void this.downloadTxt());
    $(this.doc, "btn-dl-html").addEventListener("click", () => void this.downloadHtml());
  }

  /** Runs an export against the frame that is on screen. */
  private async exportWith<T>(fn: () => Promise<T>): Promise<T | null> {
    if (!this.loaded || !this.lastFrame) {
      this.notify("Open an image, GIF or video first.", "error");
      return null;
    }
    this.exporting = true;
    try {
      await this.idle(); // let any frame that is being rendered finish and be shown
      return await fn();
    } catch (e) {
      this.fail(e);
      return null;
    } finally {
      this.exporting = false;
      if (this.loaded?.kind === "video") this.requestRender();
    }
  }

  async copyBraille(): Promise<void> {
    const text = await this.exportWith(() => this.d.engine.exportText(this.settings.export.blankBraille));
    if (text === null) return;
    try {
      await this.d.copy(text);
      this.notify(`Copied ${text.split("\n").length - 1} lines of Braille`);
    } catch (e) {
      this.fail(e);
    }
  }

  /** The ANSI depth to export: monochrome display means no colour codes. */
  private ansiDepth() {
    return this.settings.display.mono ? "mono" : this.settings.export.ansiDepth;
  }

  async copyWithColor(): Promise<void> {
    const text = await this.exportWith(() => this.d.engine.exportAnsi(this.ansiDepth()));
    if (text === null) return;
    try {
      await this.d.copy(text);
      this.notify("Copied with ANSI colour codes. Paste into a terminal to see the colours.");
    } catch (e) {
      this.fail(e);
    }
  }

  async downloadTxt(): Promise<void> {
    const text = await this.exportWith(() => this.d.engine.exportText(this.settings.export.blankBraille));
    if (text === null) return;
    this.d.download(exportFilename(this.loaded?.name ?? null, "braille", "txt"), text, "text/plain");
    this.notify("Saved TXT");
  }

  async downloadHtml(): Promise<void> {
    const name = this.loaded?.name ?? "BTE";
    const html = await this.exportWith(() => this.d.engine.exportHtml(name, this.settings.display.mono));
    if (html === null) return;
    this.d.download(exportFilename(this.loaded?.name ?? null, "braille", "html"), html, "text/html");
    this.notify("Saved HTML");
  }

  // ------------------------------------------------------------ keyboard

  private bindKeyboard(): void {
    this.doc.addEventListener(
      "keydown",
      (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName ?? "";
      const typing = tag === "SELECT" || tag === "TEXTAREA" || (tag === "INPUT" && (target as HTMLInputElement).type !== "range" && (target as HTMLInputElement).type !== "checkbox");
      if (typing || tag === "BUTTON" && e.key === " ") return;
      switch (e.key) {
        case " ":
          e.preventDefault();
          this.togglePlay();
          break;
        case "ArrowLeft":
          if (tag !== "INPUT") this.stepBackward();
          break;
        case "ArrowRight":
          if (tag !== "INPUT") this.stepForward();
          break;
        case "[":
        case "]": {
          const current = Number(this.select("speed").value);
          const i = SPEEDS.findIndex((s) => s === current);
          const next = SPEEDS[Math.max(0, Math.min(SPEEDS.length - 1, (i < 0 ? 3 : i) + (e.key === "]" ? 1 : -1)))]!;
          this.setSpeed(next);
          break;
        }
        case "m":
        case "M":
          if (this.loaded?.kind === "video") this.toggleMute();
          break;
        case "l":
        case "L":
          this.setLoop(!this.input("loop").checked);
          break;
        case "o":
        case "O":
          this.input("file-input").click();
          break;
        case "c":
        case "C":
          void this.copyBraille();
          break;
        default:
      }
      },
      { signal: this.globalAbort.signal },
    );
  }

  // ------------------------------------------------------------ lifecycle

  /** Waits until all queued rendering has finished (used by tests). */
  whenIdle(): Promise<void> {
    return this.idle();
  }

  /** Releases the media, removes the document listeners and disposes the engine. */
  dispose(): void {
    this.loadToken++;
    this.globalAbort.abort();
    this.unloadMedia();
    this.d.engine.dispose();
  }
}
