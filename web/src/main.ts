import "./styles.css";
import { App } from "./app";
import { createEngine } from "./worker-client";
import { downloadText, copyText } from "./exporter";
import { FrameGrabber } from "./video-source";

async function decodeBrowserImage(file: File) {
  const bitmap = await createImageBitmap(file);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("a 2D canvas is not available");
    ctx.drawImage(bitmap, 0, 0);
    const data = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
    return { rgba: data.data, width: bitmap.width, height: bitmap.height };
  } finally {
    bitmap.close();
  }
}

const SAMPLES = {
  image: ["samples/colorbars.png", "image/png"],
  gif: ["samples/demo.gif", "image/gif"],
  video: ["samples/demo.mp4", "video/mp4"],
} as const;

async function main(): Promise<void> {
  const status = document.getElementById("status");
  if (status) status.textContent = "Starting the rendering engine…";
  let engine;
  try {
    engine = await createEngine();
  } catch (e) {
    if (status) status.textContent = `The rendering engine could not start: ${e instanceof Error ? e.message : String(e)}`;
    throw e;
  }
  const grabber = new FrameGrabber(document);
  const app = new App({
    doc: document,
    engine,
    storage: (() => {
      try {
        return window.localStorage;
      } catch {
        return null;
      }
    })(),
    now: () => performance.now(),
    raf: (cb) => requestAnimationFrame(cb),
    caf: (h) => cancelAnimationFrame(h),
    createObjectURL: (b) => URL.createObjectURL(b),
    revokeObjectURL: (u) => URL.revokeObjectURL(u),
    copy: (t) => copyText(t),
    download: (name, text, mime) => downloadText(name, text, mime),
    decodeBrowserImage,
    grabVideoFrame: (video, plan) => grabber.grab(video, plan),
    fetchSample: async (kind) => {
      const [path, type] = SAMPLES[kind];
      const res = await fetch(new URL(path, document.baseURI));
      if (!res.ok) throw new Error(`could not load the sample (${res.status})`);
      return new File([await res.blob()], path.split("/").pop()!, { type });
    },
  });
  if (status) status.textContent = "No file loaded";
  window.addEventListener("pagehide", () => app.dispose(), { once: true });
}

void main();
