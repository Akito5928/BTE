// Settings shared by the UI, the worker protocol and persistence.
// Names and ranges mirror the BTE command line / config file.

export const RENDER_MODES = ["adaptive", "luminance", "edge", "solid"] as const;
export const DITHER_MODES = ["none", "ordered", "floyd-steinberg"] as const;
export const FIT_MODES = ["contain", "cover", "fill"] as const;
export const SCALE_FILTERS = ["lanczos3", "triangle", "nearest"] as const;
export const ANSI_DEPTHS = ["truecolor", "256", "16", "mono"] as const;

export type RenderMode = (typeof RENDER_MODES)[number];
export type DitherMode = (typeof DITHER_MODES)[number];
export type FitMode = (typeof FIT_MODES)[number];
export type ScaleFilter = (typeof SCALE_FILTERS)[number];
export type AnsiDepth = (typeof ANSI_DEPTHS)[number];

/** Sent to the WebAssembly engine (camelCase JSON). */
export interface RenderSettings {
  mode: RenderMode;
  dither: DitherMode;
  fit: FitMode;
  scaleFilter: ScaleFilter;
  threshold: number;
  contrast: number;
  brightness: number;
  cellAspect: number;
  cols: number;
  rows: number;
  background: string;
}

/** How the preview canvas is drawn (does not affect exports). */
export interface DisplaySettings {
  /** Pixels per dot cell on the canvas. */
  pitch: number;
  /** Draw every lit dot in white instead of its colour. */
  mono: boolean;
  /** Draw unlit dots faintly, like a real Braille display. */
  showUnlit: boolean;
}

export interface ExportSettings {
  ansiDepth: AnsiDepth;
  /** Use U+2800 instead of spaces for empty cells. */
  blankBraille: boolean;
}

export interface AppSettings {
  render: RenderSettings;
  display: DisplaySettings;
  export: ExportSettings;
}

export const RANGES = {
  threshold: { min: 0, max: 1, step: 0.01 },
  contrast: { min: 0, max: 4, step: 0.05 },
  brightness: { min: -1, max: 1, step: 0.05 },
  cols: { min: 10, max: 400, step: 1 },
  rows: { min: 5, max: 200, step: 1 },
  cellAspect: { min: 0.1, max: 2, step: 0.01 },
  pitch: { min: 2, max: 8, step: 1 },
} as const;

export const DEFAULT_SETTINGS: AppSettings = {
  render: {
    mode: "adaptive",
    dither: "none",
    fit: "contain",
    scaleFilter: "lanczos3",
    threshold: 0.5,
    contrast: 1,
    brightness: 0,
    cellAspect: 0.5,
    cols: 120,
    rows: 60,
    background: "#000000",
  },
  display: { pitch: 4, mono: false, showUnlit: false },
  export: { ansiDepth: "truecolor", blankBraille: false },
};

export const SIZE_PRESETS: Record<string, { cols: number; rows: number }> = {
  "80x24": { cols: 80, rows: 24 },
  "120x40": { cols: 120, rows: 40 },
  "160x45": { cols: 160, rows: 45 },
  "200x60": { cols: 200, rows: 60 },
};

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function pick<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === "string" && (allowed as readonly string[]).includes(value)
    ? (value as T)
    : fallback;
}

function num(value: unknown, range: { min: number; max: number }, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value)
    ? clamp(value, range.min, range.max)
    : fallback;
}

export function isHexColor(value: unknown): value is string {
  return typeof value === "string" && /^#[0-9a-fA-F]{6}$/.test(value);
}

/** Merges untrusted data (for example from localStorage) over the defaults. */
export function sanitizeSettings(raw: unknown): AppSettings {
  const d = DEFAULT_SETTINGS;
  const obj = (v: unknown): Record<string, unknown> =>
    typeof v === "object" && v !== null ? (v as Record<string, unknown>) : {};
  const root = obj(raw);
  const r = obj(root.render);
  const di = obj(root.display);
  const ex = obj(root.export);
  return {
    render: {
      mode: pick(r.mode, RENDER_MODES, d.render.mode),
      dither: pick(r.dither, DITHER_MODES, d.render.dither),
      fit: pick(r.fit, FIT_MODES, d.render.fit),
      scaleFilter: pick(r.scaleFilter, SCALE_FILTERS, d.render.scaleFilter),
      threshold: num(r.threshold, RANGES.threshold, d.render.threshold),
      contrast: num(r.contrast, RANGES.contrast, d.render.contrast),
      brightness: num(r.brightness, RANGES.brightness, d.render.brightness),
      cellAspect: num(r.cellAspect, RANGES.cellAspect, d.render.cellAspect),
      cols: Math.round(num(r.cols, RANGES.cols, d.render.cols)),
      rows: Math.round(num(r.rows, RANGES.rows, d.render.rows)),
      background: isHexColor(r.background) ? r.background.toLowerCase() : d.render.background,
    },
    display: {
      pitch: Math.round(num(di.pitch, RANGES.pitch, d.display.pitch)),
      mono: typeof di.mono === "boolean" ? di.mono : d.display.mono,
      showUnlit: typeof di.showUnlit === "boolean" ? di.showUnlit : d.display.showUnlit,
    },
    export: {
      ansiDepth: pick(ex.ansiDepth, ANSI_DEPTHS, d.export.ansiDepth),
      blankBraille: typeof ex.blankBraille === "boolean" ? ex.blankBraille : d.export.blankBraille,
    },
  };
}

const STORAGE_KEY = "bte-web:settings:v1";

export interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export function loadSettings(store: KeyValueStore | null): AppSettings {
  try {
    const text = store?.getItem(STORAGE_KEY);
    return sanitizeSettings(text ? JSON.parse(text) : null);
  } catch {
    return structuredClone(DEFAULT_SETTINGS);
  }
}

export function saveSettings(store: KeyValueStore | null, settings: AppSettings): void {
  try {
    store?.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Storage may be unavailable (private mode, quota): settings just do not persist.
  }
}

export function parseHexColor(hex: string): [number, number, number] {
  const h = isHexColor(hex) ? hex : "#000000";
  return [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
}
