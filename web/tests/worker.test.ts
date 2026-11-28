import { describe, expect, it, vi } from "vitest";
import { WorkerEngine, type WorkerLike } from "../src/worker-client";
import { handleRequest, type WorkerRequest, type WorkerResponse } from "../src/worker-protocol";
import { baseRender, createTestEngine, fixtureBytes } from "./helpers";

/** A worker whose "thread" is the real protocol handler running on a real WASM engine. */
class LoopbackWorker implements WorkerLike {
  onmessage: ((e: MessageEvent<WorkerResponse>) => void) | null = null;
  onerror: ((e: ErrorEvent) => void) | null = null;
  terminated = false;
  transfers: Transferable[][] = [];
  engine = createTestEngine();
  postMessage(message: unknown, transfer: Transferable[] = []): void {
    this.transfers.push(transfer);
    const request = message as WorkerRequest;
    void handleRequest(this.engine, request).then(({ response }) => {
      queueMicrotask(() => this.onmessage?.({ data: response } as MessageEvent<WorkerResponse>));
    });
  }
  terminate(): void {
    this.terminated = true;
    this.engine.dispose();
  }
}

describe("worker protocol", () => {
  it("runs requests and reports errors without throwing", async () => {
    const engine = createTestEngine();
    const ok = await handleRequest(engine, { id: 1, method: "setSettings", args: [baseRender()] });
    expect(ok.response).toEqual({ id: 1, ok: true, result: undefined });
    const bad = await handleRequest(engine, { id: 2, method: "renderFrame", args: [0] });
    expect(bad.response).toMatchObject({ id: 2, ok: false });
    expect((bad.response as { error: string }).error).toMatch(/no image loaded/);
    const unknown = await handleRequest(engine, { id: 3, method: "dispose" as never, args: [] });
    expect(unknown.response).toMatchObject({ ok: false });
    engine.dispose();
  });

  it("transfers rendered cells instead of copying them", async () => {
    const engine = createTestEngine();
    await handleRequest(engine, { id: 1, method: "setSettings", args: [baseRender()] });
    await handleRequest(engine, { id: 2, method: "load", args: [fixtureBytes("testsrc.png")] });
    const { response, transfer } = await handleRequest(engine, { id: 3, method: "renderFrame", args: [0] });
    expect(response.ok).toBe(true);
    const frame = (response as { result: { cells: Uint8Array } }).result;
    expect(transfer).toEqual([frame.cells.buffer]);
    engine.dispose();
  });
});

describe("WorkerEngine", () => {
  it("renders through the worker boundary and transfers input buffers", async () => {
    const worker = new LoopbackWorker();
    const engine = new WorkerEngine(worker);
    await engine.setSettings(baseRender({ cols: 20, rows: 8 }));
    const info = await engine.load(fixtureBytes("anim.gif"));
    expect(info.frames).toBe(10);
    const frame = await engine.renderFrame(3);
    expect(frame.cells.length).toBe(frame.cols * frame.rows * 4);
    expect((await engine.exportText(false)).length).toBeGreaterThan(10);
    // load() moved its ArrayBuffer to the worker.
    expect(worker.transfers[1]).toHaveLength(1);
    engine.dispose();
    expect(worker.terminated).toBe(true);
  });

  it("matches the in-thread engine exactly", async () => {
    const viaWorker = new WorkerEngine(new LoopbackWorker());
    const direct = createTestEngine();
    for (const e of [viaWorker, direct]) {
      await e.setSettings(baseRender({ mode: "edge", dither: "ordered" }));
      await e.load(fixtureBytes("photo.jpg"));
    }
    const a = await viaWorker.renderFrame(0);
    const b = await direct.renderFrame(0);
    expect(Array.from(a.cells)).toEqual(Array.from(b.cells));
    expect(await viaWorker.exportAnsi("256")).toBe(await direct.exportAnsi("256"));
    viaWorker.dispose();
    direct.dispose();
  });

  it("rejects calls that fail in the worker", async () => {
    const engine = new WorkerEngine(new LoopbackWorker());
    await expect(engine.renderFrame(0)).rejects.toThrow(/no image loaded/);
    engine.dispose();
  });

  it("fails pending calls when the worker crashes and after dispose", async () => {
    const hung: WorkerLike = { postMessage: vi.fn(), terminate: vi.fn(), onmessage: null, onerror: null };
    const engine = new WorkerEngine(hung);
    const pending = engine.plan(10, 10);
    hung.onerror?.({ message: "boom" } as ErrorEvent);
    await expect(pending).rejects.toThrow(/boom/);

    const second = engine.plan(1, 1);
    engine.dispose();
    await expect(second).rejects.toThrow(/disposed/);
    expect(hung.terminate).toHaveBeenCalledOnce();
    await expect(engine.plan(1, 1)).rejects.toThrow(/disposed/);
  });

  it("ignores responses for unknown ids", () => {
    const w = new LoopbackWorker();
    const engine = new WorkerEngine(w);
    expect(() => w.onmessage?.({ data: { id: 999, ok: true, result: 1 } } as MessageEvent<WorkerResponse>)).not.toThrow();
    engine.dispose();
  });
});
