import { describe, expect, it } from "vitest";
import { formatBytes, formatTime } from "../src/format";
import { classifyFile } from "../src/media-kind";
import { drawArgs, scheduleNextFrame, supportsVideoFrameCallback } from "../src/video-source";

const bytes = (...b: number[]) => new Uint8Array([...b, ...new Array(Math.max(0, 16 - b.length)).fill(0)]);
const ascii = (s: string) => bytes(...[...s].map((c) => c.charCodeAt(0)));

describe("format", () => {
  it("formats times", () => {
    expect(formatTime(0)).toBe("00:00");
    expect(formatTime(84.9)).toBe("01:24");
    expect(formatTime(3723)).toBe("1:02:03");
    for (const bad of [null, undefined, NaN, -1, Infinity]) expect(formatTime(bad)).toBe("--:--");
  });

  it("formats sizes", () => {
    expect(formatBytes(10)).toBe("10 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
  });
});

describe("classifyFile", () => {
  it("trusts magic bytes over names", () => {
    expect(classifyFile("x.mp4", "video/mp4", bytes(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a))).toBe("image");
    expect(classifyFile("x.png", "", bytes(0xff, 0xd8, 0xff, 0xe0))).toBe("image");
    expect(classifyFile("x.bin", "", ascii("BM"))).toBe("image");
    expect(classifyFile("x.bin", "", ascii("RIFF\0\0\0\0WEBPVP8 "))).toBe("image");
    expect(classifyFile("x.jpg", "image/jpeg", ascii("GIF89a"))).toBe("gif");
    expect(classifyFile("x.bin", "", ascii("GIF87a"))).toBe("gif");
  });

  it("recognises video by MIME or extension", () => {
    expect(classifyFile("a.mp4", "video/mp4", bytes(0, 0, 0, 0x18))).toBe("video");
    expect(classifyFile("a.MKV", "", bytes(0x1a, 0x45))).toBe("video");
    expect(classifyFile("a.webm", "", bytes())).toBe("video");
  });

  it("leaves other images to the browser decoder", () => {
    expect(classifyFile("a.avif", "image/avif", ascii("\0\0\0\x1cftypavif"))).toBe("browser-image");
    expect(classifyFile("a.svg", "", ascii("<svg"))).toBe("browser-image");
    expect(classifyFile("noext", "image/x-icon", bytes())).toBe("browser-image");
  });

  it("rejects everything else", () => {
    expect(classifyFile("notes.txt", "text/plain", ascii("hello"))).toBe("unsupported");
    expect(classifyFile("README", "", bytes())).toBe("unsupported");
    expect(classifyFile("a.pdf", "application/pdf", ascii("%PDF-1.7"))).toBe("unsupported");
  });
});

describe("video frame helpers", () => {
  it("draws the whole frame without a crop", () => {
    expect(drawArgs({ dotsW: 160, dotsH: 90, crop: null }, 1920, 1080)).toEqual({ sx: 0, sy: 0, sw: 1920, sh: 1080, dw: 160, dh: 90 });
  });

  it("applies the cover crop", () => {
    expect(drawArgs({ dotsW: 96, dotsH: 96, crop: [350, 0, 900, 900] }, 1600, 900)).toEqual({
      sx: 350, sy: 0, sw: 900, sh: 900, dw: 96, dh: 96,
    });
  });

  it("uses requestVideoFrameCallback when present and cancels it", () => {
    const calls: string[] = [];
    const video = {
      requestVideoFrameCallback: (cb: () => void) => {
        calls.push("request");
        cb();
        return 7;
      },
      cancelVideoFrameCallback: (h: number) => calls.push(`cancel${h}`),
    };
    expect(supportsVideoFrameCallback(video)).toBe(true);
    let fired = 0;
    const cancel = scheduleNextFrame(video, () => fired++);
    expect(fired).toBe(1);
    cancel();
    expect(calls).toEqual(["request", "cancel7"]);
  });

  it("falls back to animation frames", () => {
    const log: string[] = [];
    const video = {};
    expect(supportsVideoFrameCallback(video)).toBe(false);
    let fired = 0;
    const cancel = scheduleNextFrame(
      video,
      () => fired++,
      (cb) => {
        log.push("raf");
        cb();
        return 3;
      },
      (h) => log.push(`caf${h}`),
    );
    expect(fired).toBe(1);
    cancel();
    expect(log).toEqual(["raf", "caf3"]);
  });
});
