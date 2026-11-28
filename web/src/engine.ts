// Contract between the UI and the rendering engine. The engine is
// WebAssembly (the BTE core); it runs in a Web Worker when available.

import type { AnsiDepth, RenderSettings } from "./settings";

export interface MediaInfo {
  kind: "image" | "gif";
  width: number;
  height: number;
  frames: number;
  /** Display time of each frame in seconds. */
  durations: number[];
  total: number;
  /** null = play once, 0 = forever, n = n more times. */
  loopCount: number | null;
  animated: boolean;
}

export interface Plan {
  dotsW: number;
  dotsH: number;
  /** [x, y, width, height] of the source to use (cover fit), or null. */
  crop: [number, number, number, number] | null;
}

/** `cells` holds 4 bytes per cell: [dot mask, r, g, b]. */
export interface Frame {
  cols: number;
  rows: number;
  cells: Uint8Array;
}

export interface RenderEngine {
  load(bytes: ArrayBuffer): Promise<MediaInfo>;
  loadRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<MediaInfo>;
  setSettings(settings: RenderSettings): Promise<void>;
  renderFrame(index: number): Promise<Frame>;
  renderRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<Frame>;
  plan(srcW: number, srcH: number): Promise<Plan>;
  exportText(blankBraille: boolean): Promise<string>;
  exportAnsi(depth: AnsiDepth): Promise<string>;
  exportHtml(title: string, mono: boolean): Promise<string>;
  /** Releases the loaded media (not the engine). */
  clear(): Promise<void>;
  /** Releases everything, including the WebAssembly memory. */
  dispose(): void;
}

/** Method names that can be called on an engine across the worker boundary. */
export type EngineMethod =
  | "load"
  | "loadRgba"
  | "setSettings"
  | "renderFrame"
  | "renderRgba"
  | "plan"
  | "exportText"
  | "exportAnsi"
  | "exportHtml"
  | "clear";
