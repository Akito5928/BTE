// RenderEngine that talks to the worker. Falls back to running the
// WebAssembly engine on the main thread when workers are unavailable.

import type { EngineMethod, Frame, MediaInfo, Plan, RenderEngine } from "./engine";
import type { AnsiDepth, RenderSettings } from "./settings";
import type { WorkerRequest, WorkerResponse } from "./worker-protocol";

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
}

/** Minimal Worker surface, so tests can supply a fake. */
export interface WorkerLike {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  terminate(): void;
  onmessage: ((event: MessageEvent<WorkerResponse>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
}

export class WorkerEngine implements RenderEngine {
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private worker: WorkerLike | null;

  constructor(worker: WorkerLike) {
    this.worker = worker;
    worker.onmessage = (event) => {
      const msg = event.data;
      const p = this.pending.get(msg.id);
      if (!p) return;
      this.pending.delete(msg.id);
      if (msg.ok) p.resolve(msg.result);
      else p.reject(new Error(msg.error));
    };
    worker.onerror = (event) => {
      this.failAll(new Error(event.message || "the rendering worker crashed"));
    };
  }

  private failAll(error: Error): void {
    for (const p of this.pending.values()) p.reject(error);
    this.pending.clear();
  }

  private call<T>(method: EngineMethod, args: unknown[], transfer: Transferable[] = []): Promise<T> {
    const worker = this.worker;
    if (!worker) return Promise.reject(new Error("the engine has been disposed"));
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
      const request: WorkerRequest = { id, method, args };
      worker.postMessage(request, transfer);
    });
  }

  load(bytes: ArrayBuffer): Promise<MediaInfo> {
    return this.call("load", [bytes], [bytes]);
  }

  loadRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<MediaInfo> {
    return this.call("loadRgba", [rgba, width, height], [rgba.buffer]);
  }

  setSettings(settings: RenderSettings): Promise<void> {
    return this.call("setSettings", [settings]);
  }

  renderFrame(index: number): Promise<Frame> {
    return this.call("renderFrame", [index]);
  }

  renderRgba(rgba: Uint8ClampedArray, width: number, height: number): Promise<Frame> {
    return this.call("renderRgba", [rgba, width, height], [rgba.buffer]);
  }

  plan(srcW: number, srcH: number): Promise<Plan> {
    return this.call("plan", [srcW, srcH]);
  }

  exportText(blankBraille: boolean): Promise<string> {
    return this.call("exportText", [blankBraille]);
  }

  exportAnsi(depth: AnsiDepth): Promise<string> {
    return this.call("exportAnsi", [depth]);
  }

  exportHtml(title: string, mono: boolean): Promise<string> {
    return this.call("exportHtml", [title, mono]);
  }

  clear(): Promise<void> {
    return this.call("clear", []);
  }

  dispose(): void {
    this.failAll(new Error("the engine has been disposed"));
    this.worker?.terminate();
    this.worker = null;
  }
}

/** Creates the best available engine: a worker, else the main thread. */
export async function createEngine(): Promise<RenderEngine> {
  if (typeof Worker !== "undefined") {
    try {
      const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
      const engine = new WorkerEngine(worker as unknown as WorkerLike);
      // A cheap round trip proves the worker and the WebAssembly module started.
      await engine.clear();
      return engine;
    } catch (e) {
      console.warn("Web Worker unavailable, rendering on the main thread:", e);
    }
  }
  const { default: init, Session } = await import("./wasm/bte_wasm.js");
  await init();
  const { WasmEngine } = await import("./wasm-engine");
  return new WasmEngine(new Session());
}
