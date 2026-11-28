import { describe, expect, it } from "vitest";
import {
  DEFAULT_SETTINGS,
  RANGES,
  isHexColor,
  loadSettings,
  parseHexColor,
  sanitizeSettings,
  saveSettings,
  type KeyValueStore,
} from "../src/settings";

class MemoryStore implements KeyValueStore {
  data = new Map<string, string>();
  getItem(k: string) {
    return this.data.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.data.set(k, v);
  }
}

describe("defaults mirror the command line", () => {
  it("uses the CLI's default values", () => {
    const r = DEFAULT_SETTINGS.render;
    expect([r.mode, r.dither, r.fit, r.scaleFilter]).toEqual(["adaptive", "none", "contain", "lanczos3"]);
    expect([r.threshold, r.cellAspect, r.contrast, r.brightness]).toEqual([0.5, 0.5, 1, 0]);
  });

  it("ranges match the CLI's validation", () => {
    expect(RANGES.threshold).toMatchObject({ min: 0, max: 1 });
    expect(RANGES.contrast).toMatchObject({ min: 0, max: 4 });
    expect(RANGES.brightness).toMatchObject({ min: -1, max: 1 });
    expect(RANGES.cellAspect).toMatchObject({ min: 0.1, max: 2 });
  });
});

describe("sanitizeSettings", () => {
  it("returns the defaults for nothing or garbage", () => {
    for (const bad of [null, undefined, 5, "x", [], { render: 3 }]) expect(sanitizeSettings(bad)).toEqual(DEFAULT_SETTINGS);
  });

  it("keeps valid values and fixes invalid ones", () => {
    const s = sanitizeSettings({
      render: { mode: "edge", dither: "bogus", threshold: 9, contrast: -3, cols: 99.6, rows: "x", background: "#ABCDEF", fit: "cover" },
      display: { pitch: 100, mono: "yes", showUnlit: true },
      export: { ansiDepth: "256", blankBraille: 1 },
    });
    expect(s.render.mode).toBe("edge");
    expect(s.render.dither).toBe("none");
    expect(s.render.threshold).toBe(1);
    expect(s.render.contrast).toBe(0);
    expect(s.render.cols).toBe(100);
    expect(s.render.rows).toBe(DEFAULT_SETTINGS.render.rows);
    expect(s.render.background).toBe("#abcdef");
    expect(s.render.fit).toBe("cover");
    expect(s.display).toEqual({ pitch: 8, mono: false, showUnlit: true });
    expect(s.export).toEqual({ ansiDepth: "256", blankBraille: false });
  });

  it("rejects NaN and infinity", () => {
    const s = sanitizeSettings({ render: { threshold: NaN, brightness: Infinity } });
    expect(s.render.threshold).toBe(0.5);
    expect(s.render.brightness).toBe(0);
  });
});

describe("persistence", () => {
  it("round-trips through storage", () => {
    const store = new MemoryStore();
    const s = structuredClone(DEFAULT_SETTINGS);
    s.render.mode = "solid";
    s.display.pitch = 6;
    saveSettings(store, s);
    expect(loadSettings(store)).toEqual(s);
  });

  it("survives corrupt, missing or throwing storage", () => {
    const store = new MemoryStore();
    store.setItem("bte-web:settings:v1", "{not json");
    expect(loadSettings(store)).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings(null)).toEqual(DEFAULT_SETTINGS);
    const throwing: KeyValueStore = {
      getItem() {
        throw new Error("denied");
      },
      setItem() {
        throw new Error("quota");
      },
    };
    expect(loadSettings(throwing)).toEqual(DEFAULT_SETTINGS);
    expect(() => saveSettings(throwing, DEFAULT_SETTINGS)).not.toThrow();
  });
});

describe("colours", () => {
  it("validates and parses #rrggbb", () => {
    expect(isHexColor("#a0b1c2")).toBe(true);
    for (const bad of ["a0b1c2", "#fff", "#12345g", 5, null]) expect(isHexColor(bad)).toBe(false);
    expect(parseHexColor("#102030")).toEqual([16, 32, 48]);
    expect(parseHexColor("nope")).toEqual([0, 0, 0]);
  });
});
