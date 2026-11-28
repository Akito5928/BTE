// Web Worker entry: owns the WebAssembly engine so decoding and rendering
// never block the UI thread.

import init, { Session } from "./wasm/bte_wasm.js";
import { WasmEngine } from "./wasm-engine";
import { handleRequest, type WorkerRequest } from "./worker-protocol";

const ctx = self as unknown as {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  onmessage: ((event: MessageEvent<WorkerRequest>) => void) | null;
};

const ready = init().then(() => new WasmEngine(new Session()));

ctx.onmessage = async (event) => {
  const engine = await ready;
  const { response, transfer } = await handleRequest(engine, event.data);
  ctx.postMessage(response, transfer);
};
