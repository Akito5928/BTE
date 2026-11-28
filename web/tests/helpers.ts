import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { initSync, Session } from "../src/wasm/bte_wasm.js";
import { WasmEngine } from "../src/wasm-engine";
import { DEFAULT_SETTINGS, type RenderSettings } from "../src/settings";

const here = dirname(fileURLToPath(import.meta.url));
export const fixturePath = (name: string) => join(here, "fixtures", name);
export const goldenPath = (name: string) => join(here, "golden", name);

let wasm: ReturnType<typeof initSync> | null = null;

/** Loads the WebAssembly module once (synchronously, from disk). */
export function loadWasm(): ReturnType<typeof initSync> {
  wasm ??= initSync({ module: readFileSync(join(here, "..", "src", "wasm", "bte_wasm_bg.wasm")) });
  return wasm;
}

export function createTestEngine(): WasmEngine {
  loadWasm();
  return new WasmEngine(new Session());
}

export function fixtureBytes(name: string): ArrayBuffer {
  const buf = readFileSync(fixturePath(name));
  return buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength) as ArrayBuffer;
}

export const baseRender = (over: Partial<RenderSettings> = {}): RenderSettings => ({
  ...DEFAULT_SETTINGS.render,
  cols: 40,
  rows: 14,
  ...over,
});
