// Grabbing frames from an HTMLVideoElement for the engine.
//
// The browser scales each video frame to the dot grid on the GPU (using the
// plan computed by the BTE core, so aspect ratio and cover crop match the
// terminal player); only that small RGBA image is handed to WebAssembly.

import type { Plan } from "./engine";

export interface DrawArgs {
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  dw: number;
  dh: number;
}

/** Arguments for `drawImage(video, sx, sy, sw, sh, 0, 0, dw, dh)`. */
export function drawArgs(plan: Plan, videoWidth: number, videoHeight: number): DrawArgs {
  const crop = plan.crop;
  return {
    sx: crop ? crop[0] : 0,
    sy: crop ? crop[1] : 0,
    sw: crop ? crop[2] : videoWidth,
    sh: crop ? crop[3] : videoHeight,
    dw: plan.dotsW,
    dh: plan.dotsH,
  };
}

export type Cancel = () => void;

interface FrameCallbackVideo {
  requestVideoFrameCallback?: (cb: (now: number, metadata: unknown) => void) => number;
  cancelVideoFrameCallback?: (handle: number) => void;
}

export function supportsVideoFrameCallback(video: object): boolean {
  return typeof (video as FrameCallbackVideo).requestVideoFrameCallback === "function";
}

/**
 * Calls `cb` once for the next presented video frame. Uses
 * requestVideoFrameCallback where available (exactly one call per decoded
 * frame, in sync with the media clock) and requestAnimationFrame elsewhere.
 */
export function scheduleNextFrame(
  video: object,
  cb: () => void,
  raf: (cb: () => void) => number = (f) => requestAnimationFrame(f),
  caf: (handle: number) => void = (h) => cancelAnimationFrame(h),
): Cancel {
  const v = video as FrameCallbackVideo;
  if (supportsVideoFrameCallback(video)) {
    const handle = v.requestVideoFrameCallback!(() => cb());
    return () => v.cancelVideoFrameCallback?.(handle);
  }
  const handle = raf(cb);
  return () => caf(handle);
}

/** Scales video frames into a reusable small canvas and reads the pixels back. */
export class FrameGrabber {
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;

  constructor(doc: Document = document) {
    this.canvas = doc.createElement("canvas");
    const ctx = this.canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("a 2D canvas is not available");
    this.ctx = ctx;
    this.ctx.imageSmoothingEnabled = true;
    this.ctx.imageSmoothingQuality = "high";
  }

  /** Returns the current frame scaled to the plan, as RGBA pixels. */
  grab(video: HTMLVideoElement, plan: Plan): { rgba: Uint8ClampedArray; width: number; height: number } {
    const a = drawArgs(plan, video.videoWidth, video.videoHeight);
    if (this.canvas.width !== a.dw || this.canvas.height !== a.dh) {
      this.canvas.width = a.dw;
      this.canvas.height = a.dh;
      this.ctx.imageSmoothingEnabled = true;
      this.ctx.imageSmoothingQuality = "high";
    }
    this.ctx.drawImage(video, a.sx, a.sy, a.sw, a.sh, 0, 0, a.dw, a.dh);
    const image = this.ctx.getImageData(0, 0, a.dw, a.dh);
    return { rgba: image.data, width: a.dw, height: a.dh };
  }

  dispose(): void {
    this.canvas.width = 0;
    this.canvas.height = 0;
  }
}
