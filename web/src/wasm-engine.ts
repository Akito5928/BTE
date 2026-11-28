// RenderEngine backed directly by the WebAssembly module. Used inside the
// worker, as the main-thread fallback, and by the Node tests.

import type { Frame, MediaInfo, Plan, RenderEngine } from "./engine";
import type { AnsiDepth, RenderSettings } from "./settings";

/** The subset of the wasm-bindgen `Session` class that is used. */
export interface WasmSession {
  load(bytes: Uint8Array): string;
  loadRgba(rgba: Uint8Array, width: number, height: number): string;
  setSettings(json: string): void;
  renderFrame(index: number): WasmFrame;
  renderRgba(rgba: Uint8Array, width: number, height: number): WasmFrame;
  plan(srcW: number, srcH: number): string;
  exportText(blankBraille: boolean): string;
  exportAnsi(depth: string): string;
  exportHtml(title: string, mono: boolean): string;
  clear(): void;
  free(): void;
}

export interface WasmFrame {
  readonly cols: number;
  readonly rows: number;
  readonly cells: Uint8Array;
  free(): void;
}

function toFrame(raw: WasmFrame): Frame {
  const frame = { cols: raw.cols, rows: raw.rows, cells: raw.cells };
  raw.free();
  return frame;
}

/** wasm-bindgen reports errors as `Error` objects; make that explicit for the UI. */
function wrap<T>(fn: () => T): T {
  try {
    return fn();
  } catch (e) {
    throw e instanceof Error ? e : new Error(String(e));
  }
}

export class WasmEngine implements RenderEngine {
  private session: WasmSession | null;

  constructor(session: WasmSession) {
    this.session = session;
  }

  private s(): WasmSession {
    if (!this.session) throw new Error("the engine has been disposed");
    return this.session;
  }

  async load(bytes: ArrayBuffer): Promise<MediaInfo> {
    return JSON.parse(wrap(() => this.s().load(new Uint8Array(bytes)))) as MediaInfo;
  }

  async loadRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<MediaInfo> {
    const bytes = new Uint8Array(rgba.buffer, rgba.byteOffset, rgba.byteLength);
    return JSON.parse(wrap(() => this.s().loadRgba(bytes, width, height))) as MediaInfo;
  }

  async setSettings(settings: RenderSettings): Promise<void> {
    wrap(() => this.s().setSettings(JSON.stringify(settings)));
  }

  async renderFrame(index: number): Promise<Frame> {
    return toFrame(wrap(() => this.s().renderFrame(index)));
  }

  async renderRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<Frame> {
    const bytes = new Uint8Array(rgba.buffer, rgba.byteOffset, rgba.byteLength);
    return toFrame(wrap(() => this.s().renderRgba(bytes, width, height)));
  }

  async plan(srcW: number, srcH: number): Promise<Plan> {
    return JSON.parse(wrap(() => this.s().plan(srcW, srcH))) as Plan;
  }

  async exportText(blankBraille: boolean): Promise<string> {
    return wrap(() => this.s().exportText(blankBraille));
  }

  async exportAnsi(depth: AnsiDepth): Promise<string> {
    return wrap(() => this.s().exportAnsi(depth));
  }

  async exportHtml(title: string, mono: boolean): Promise<string> {
    return wrap(() => this.s().exportHtml(title, mono));
  }

  async clear(): Promise<void> {
    this.s().clear();
  }

  dispose(): void {
    this.session?.free();
    this.session = null;
  }
}
