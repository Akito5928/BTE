// Message handling shared by the worker and its tests.

import type { EngineMethod, RenderEngine } from "./engine";

export interface WorkerRequest {
  id: number;
  method: EngineMethod;
  args: unknown[];
}

export type WorkerResponse =
  | { id: number; ok: true; result: unknown }
  | { id: number; ok: false; error: string };

export const ENGINE_METHODS: readonly EngineMethod[] = [
  "load",
  "loadRgba",
  "setSettings",
  "renderFrame",
  "renderRgba",
  "plan",
  "exportText",
  "exportAnsi",
  "exportHtml",
  "clear",
];

/**
 * Runs one request on `engine`. Returns the response and the buffers to
 * transfer (rendered cells are moved, not copied, back to the UI thread).
 */
export async function handleRequest(
  engine: RenderEngine,
  request: WorkerRequest,
): Promise<{ response: WorkerResponse; transfer: Transferable[] }> {
  try {
    if (!ENGINE_METHODS.includes(request.method)) throw new Error(`unknown method '${String(request.method)}'`);
    const fn = engine[request.method] as (...a: unknown[]) => Promise<unknown>;
    const result = await fn.apply(engine, request.args);
    const transfer: Transferable[] = [];
    if (result && typeof result === "object" && "cells" in result) {
      transfer.push((result as { cells: Uint8Array }).cells.buffer as ArrayBuffer);
    }
    return { response: { id: request.id, ok: true, result }, transfer };
  } catch (e) {
    return {
      response: { id: request.id, ok: false, error: e instanceof Error ? e.message : String(e) },
      transfer: [],
    };
  }
}
