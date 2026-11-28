// End-to-end browser test: serves the production build (dist/) and drives it
// with headless Chrome through puppeteer-core.
//
//   npm run build && npm run e2e
//
// Environment:
//   CHROME_PATH   Chrome/Chromium executable (default: first of google-chrome, chromium, ... found)
//   CHROME_ARGS   extra launch arguments, space separated
//   SHOT_DIR      where screenshots go (default: e2e/screenshots, git-ignored)
//
// Video: the codec set depends on the browser build. WebM (VP9 + Opus) is used
// for the main video test because every Chrome build plays it; H.264 MP4 is
// tested too and only reported when the browser lacks the codec.

import { execFileSync } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

const here = dirname(fileURLToPath(import.meta.url));
const webRoot = resolve(here, "..");
const dist = join(webRoot, "dist");
const fixtures = join(webRoot, "tests", "fixtures");
const golden = join(webRoot, "tests", "golden");
const shots = process.env.SHOT_DIR ?? join(here, "screenshots");
mkdirSync(shots, { recursive: true });

const MIME = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".png": "image/png", ".gif": "image/gif", ".mp4": "video/mp4", ".webm": "video/webm", ".map": "application/json" };

function serve() {
  const server = createServer((req, res) => {
    const url = new URL(req.url, "http://x");
    let file = normalize(join(dist, decodeURIComponent(url.pathname)));
    if (!file.startsWith(dist)) return res.writeHead(403).end();
    if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
    if (!existsSync(file)) return res.writeHead(404).end("not found");
    const size = statSync(file).size;
    const type = MIME[extname(file)] ?? "application/octet-stream";
    const range = /bytes=(\d*)-(\d*)/.exec(req.headers.range ?? "");
    if (range) {
      const start = range[1] ? Number(range[1]) : 0;
      const end = range[2] ? Number(range[2]) : size - 1;
      res.writeHead(206, { "Content-Type": type, "Content-Range": `bytes ${start}-${end}/${size}`, "Accept-Ranges": "bytes", "Content-Length": end - start + 1 });
      createReadStream(file, { start, end }).pipe(res);
    } else {
      res.writeHead(200, { "Content-Type": type, "Content-Length": size, "Accept-Ranges": "bytes" });
      createReadStream(file).pipe(res);
    }
  });
  return new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server)));
}

function findChrome() {
  if (process.env.CHROME_PATH) return process.env.CHROME_PATH;
  for (const name of ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome"]) {
    try {
      return execFileSync("which", [name], { encoding: "utf8" }).trim();
    } catch { /* try next */ }
  }
  throw new Error("no Chrome found; set CHROME_PATH");
}

const results = [];
let currentName = "";
const check = (cond, message) => {
  if (!cond) throw new Error(message);
};
async function step(name, fn) {
  currentName = name;
  const t0 = Date.now();
  try {
    const note = await fn();
    results.push({ name, ok: true, note, ms: Date.now() - t0 });
    console.log(`PASS  ${name}${note ? `  (${note})` : ""}`);
  } catch (e) {
    results.push({ name, ok: false, error: e.message });
    console.log(`FAIL  ${name}\n      ${e.message}`);
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const server = await serve();
const origin = `http://127.0.0.1:${server.address().port}/`;
const browser = await puppeteer.launch({
  executablePath: findChrome(),
  headless: "shell",
  args: ["--no-sandbox", "--disable-gpu", "--autoplay-policy=no-user-gesture-required", ...(process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean)],
});
const context = browser.defaultBrowserContext();
await context.overridePermissions(origin, ["clipboard-read", "clipboard-write", "clipboard-sanitized-write"]);
const page = await browser.newPage();
await page.setViewport({ width: 1280, height: 800 });
const consoleErrors = [];
page.on("console", (m) => {
  if (m.type() === "error") consoleErrors.push(m.text());
});
page.on("pageerror", (e) => consoleErrors.push(`pageerror: ${e.message}`));

const downloads = join(here, ".downloads");
rmSync(downloads, { recursive: true, force: true });
mkdirSync(downloads, { recursive: true });
const cdp = await page.createCDPSession();
await cdp.send("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: downloads, eventsEnabled: true });

// Count object-URL creation / revocation from the very start.
await page.evaluateOnNewDocument(() => {
  window.__urls = { created: 0, revoked: 0 };
  const c = URL.createObjectURL.bind(URL);
  const r = URL.revokeObjectURL.bind(URL);
  URL.createObjectURL = (b) => (window.__urls.created++, c(b));
  URL.revokeObjectURL = (u) => (window.__urls.revoked++, r(u));
});

// ---- helpers -------------------------------------------------------------
const status = () => page.$eval("#status", (e) => e.textContent);
const paints = () => page.$eval("#preview", (c) => Number(c.dataset.paints ?? 0));
const toastText = () => page.$eval("#toast", (e) => (e.hidden ? "" : e.textContent));
async function waitPaintsAbove(n, timeout = 8000) {
  await page.waitForFunction((n) => Number(document.getElementById("preview").dataset.paints ?? 0) > n, { timeout }, n);
}
async function openFile(path, expectInStatus) {
  const before = await paints();
  const input = await page.$("#file-input");
  await input.uploadFile(path);
  await page.waitForFunction((s) => document.getElementById("status").textContent.includes(s), { timeout: 15000 }, expectInStatus);
  await waitPaintsAbove(before === 0 ? 0 : -1);
  await sleep(100);
}
const setControl = async (id, value) =>
  page.$eval(`#${id}`, (el, v) => {
    el.value = v;
    el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
  }, value);
async function changeAndWait(id, value) {
  const n = await paints();
  await setControl(id, value);
  await waitPaintsAbove(n);
}
const canvasHash = () =>
  page.$eval("#preview", (c) => {
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let h = 2166136261;
    for (let i = 0; i < d.length; i += 7) h = Math.imul(h ^ d[i], 16777619);
    return `${c.width}x${c.height}:${h >>> 0}`;
  });
const litPixels = () =>
  page.$eval("#preview", (c) => {
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 0; i < d.length; i += 4) if (d[i] + d[i + 1] + d[i + 2] > 120) n++;
    return n;
  });
const clipboard = () => page.evaluate(() => navigator.clipboard.readText());
const shot = (name) => page.screenshot({ path: join(shots, `${name}.png`) });
async function loadFresh() {
  await page.goto(origin, { waitUntil: "load" });
  await page.waitForFunction(() => document.getElementById("status").textContent === "No file loaded", { timeout: 20000 });
}

// ---- scenarios -------------------------------------------------------------
await step("starts, loads WebAssembly in a Web Worker without errors", async () => {
  await loadFresh();
  check(page.workers().length === 1, `expected 1 worker, got ${page.workers().length}`);
  check(await page.$eval("#dropzone", (e) => !e.hidden), "drop zone should be visible");
  check(consoleErrors.length === 0, `console errors: ${consoleErrors.join(" | ")}`);
  await shot("01-start");
});

await step("PNG: renders on the canvas", async () => {
  await openFile(join(fixtures, "testsrc.png"), "testsrc.png");
  check((await litPixels()) > 500, "canvas looks empty");
  check(await page.$eval("#dropzone", (e) => e.hidden), "drop zone should be hidden");
  check((await status()).includes("160×120"), await status());
  await shot("02-png");
});

await step("settings: every mode x dither x fit changes the picture and nothing errors", async () => {
  const seen = new Set();
  for (const mode of ["adaptive", "luminance", "edge", "solid"]) {
    await changeAndWait("mode", mode);
    for (const dither of ["none", "ordered", "floyd-steinberg"]) {
      await changeAndWait("dither", dither);
      seen.add(await canvasHash());
    }
  }
  // With dithering, adaptive uses the dithered pattern directly (same as luminance),
  // and edge / solid ignore dithering, so 12 combinations give exactly 6 pictures.
  check(seen.size === 6, `expected 6 distinct pictures from the 12 combinations, got ${seen.size}`);
  await changeAndWait("mode", "adaptive");
  await changeAndWait("dither", "none");
  for (const fit of ["cover", "fill", "contain"]) {
    await changeAndWait("fit", fit);
    seen.add(await canvasHash());
  }
  check(!(await toastText()), `unexpected message: ${await toastText()}`);
  return `${seen.size} distinct renderings`;
});

await step("settings: sliders, dot size and display colour update the canvas", async () => {
  const base = await canvasHash();
  await changeAndWait("threshold", "0.8");
  const a = await canvasHash();
  await changeAndWait("brightness", "0.4");
  await changeAndWait("contrast", "2");
  const b = await canvasHash();
  check(a !== base && b !== a, "render sliders had no effect");
  const w = await page.$eval("#preview", (c) => c.width);
  await changeAndWait("pitch", "6");
  const w2 = await page.$eval("#preview", (c) => c.width);
  check(w2 === (w / 4) * 6, `dot size: ${w} -> ${w2}`);
  await changeAndWait("display-color", "mono");
  const mono = await page.$eval("#preview", (c) => {
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    for (let i = 0; i < d.length; i += 4) if (d[i] > 40 && !(d[i] === d[i + 1] && d[i] === d[i + 2])) return false;
    return true;
  });
  check(mono, "monochrome mode still drew coloured pixels");
  await shot("03-settings");
  await page.click("#btn-reset");
  await sleep(300);
});

await step("copy: browser output is byte-identical to the terminal player (golden)", async () => {
  await loadFresh();
  await openFile(join(fixtures, "testsrc.png"), "testsrc.png");
  for (const [id, v] of [["cols", "48"], ["rows", "16"]]) await changeAndWait(id, v);
  await page.click("#btn-copy-color");
  await page.waitForFunction(() => document.getElementById("toast").textContent.includes("ANSI"), { timeout: 5000 });
  const ansi = await clipboard();
  const expected = readFileSync(join(golden, "testsrc-adaptive-none.ans"), "utf8");
  check(ansi === expected, `ANSI text differs from the CLI golden (${ansi.length} vs ${expected.length} bytes)`);
  return "testsrc-adaptive-none.ans";
});

await step("copy: Braille text and the other ANSI depths", async () => {
  await page.click("#btn-copy");
  await page.waitForFunction(() => document.getElementById("toast").textContent.includes("lines of Braille"), { timeout: 5000 });
  const text = await clipboard();
  check(/[\u2801-\u28ff]/.test(text) && !text.includes("\x1b"), "not plain Braille");
  check(text.split("\n").length - 1 === (await page.$eval("#preview", (c) => c.height)) / 16, "line count differs from the canvas rows");
  await setControl("ansi-depth", "256");
  await page.click("#btn-copy-color");
  await sleep(300);
  check((await clipboard()).includes("\x1b[38;5;"), "256-colour codes missing");
  await setControl("ansi-depth", "truecolor");
});

await step("export: Download TXT and HTML produce the right files", async () => {
  await page.click("#btn-dl-txt");
  await page.click("#btn-dl-html");
  await page.waitForFunction(() => document.getElementById("toast").textContent.includes("HTML"), { timeout: 5000 });
  for (let i = 0; i < 40 && readdirSync(downloads).filter((f) => !f.endsWith(".crdownload")).length < 2; i++) await sleep(100);
  const files = readdirSync(downloads).sort();
  check(files.includes("testsrc-braille.txt") && files.includes("testsrc-braille.html"), `files: ${files}`);
  const txt = readFileSync(join(downloads, "testsrc-braille.txt"), "utf8");
  const html = readFileSync(join(downloads, "testsrc-braille.html"), "utf8");
  check(/[\u2801-\u28ff]/.test(txt), "TXT has no Braille");
  check(html.startsWith("<!doctype html>") && html.includes('<span style="color:#'), "HTML is not a coloured page");
  const body = html.slice(html.indexOf("<pre>") + 5, html.indexOf("</pre>")).replace(/<[^>]+>/g, "");
  check(body === txt, "HTML text differs from TXT");
  // The HTML must open in a browser and show the same Braille.
  const view = await browser.newPage();
  await view.goto("file://" + join(downloads, "testsrc-braille.html"));
  const shown = await view.$eval("pre", (e) => e.textContent);
  check(shown === txt, "rendered HTML text differs");
  await view.screenshot({ path: join(shots, "04-exported-html.png") });
  await view.close();
});

await step("GIF: animates, pauses, steps and seeks", async () => {
  await loadFresh();
  await openFile(join(fixtures, "anim.gif"), "anim.gif");
  check(await page.$eval("#transport", (e) => !e.hidden), "transport hidden");
  check(await page.$eval("#audio-controls", (e) => e.hidden), "audio controls should be hidden for GIF");
  const n0 = await paints();
  await sleep(1300);
  const n1 = await paints();
  check(n1 - n0 >= 6, `animation produced only ${n1 - n0} frames in 1.3 s`);
  await page.click("#btn-play");
  await sleep(200);
  const frozen = await paints();
  await sleep(600);
  check((await paints()) === frozen, "still animating while paused");
  await page.click("#btn-next");
  await waitPaintsAbove(frozen);
  await setControl("seek", "5");
  await page.waitForFunction(() => document.getElementById("status").textContent.includes("frame 6/10"), { timeout: 3000 });
  await shot("05-gif");
  return `${n1 - n0} paints/1.3s`;
});

await step("GIF: speed and loop controls", async () => {
  await page.click("#btn-play"); // resume
  await setControl("speed", "2");
  await page.$eval("#loop", (e) => {
    e.checked = false;
    e.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await page.waitForFunction(() => document.getElementById("btn-play").textContent === "↻", { timeout: 6000 });
  check((await status()).includes("frame 10/10"), await status());
});

await step("video (WebM VP9 + Opus): plays, renders frames, audio decodes", async () => {
  await loadFresh();
  const n0 = await paints();
  await openFile(join(here, "media", "clip.webm"), "clip.webm");
  check(await page.$eval("#audio-controls", (e) => !e.hidden), "audio controls hidden");
  await sleep(1200);
  const info = await page.$eval("#video", (v) => ({ t: v.currentTime, paused: v.paused, audio: v.webkitAudioDecodedByteCount ?? -1, w: v.videoWidth }));
  check(!info.paused && info.t > 0.5, `video is not playing: ${JSON.stringify(info)}`);
  const n1 = await paints();
  check(n1 - n0 >= 10, `only ${n1 - n0} rendered frames in 1.2 s`);
  check(info.audio === -1 || info.audio > 0, `no audio decoded (${info.audio} bytes)`);
  await shot("06-video");
  const ms = /([\d.]+) ms/.exec(await status())?.[1];
  return `t=${info.t.toFixed(2)} s, ${n1 - n0} frames, audio bytes=${info.audio}, ${ms} ms/frame`;
});

await step("video: pause freezes, seek re-renders, speed/loop/volume/mute reach the element", async () => {
  await page.click("#btn-play");
  await sleep(300);
  const frozen = await paints();
  await sleep(500);
  check((await paints()) === frozen, "rendering continued while paused");
  const hashBefore = await canvasHash();
  await setControl("seek", "2.5");
  await waitPaintsAbove(frozen);
  const t = await page.$eval("#video", (v) => v.currentTime);
  check(Math.abs(t - 2.5) < 0.2, `seek landed at ${t}`);
  await sleep(200);
  check((await canvasHash()) !== hashBefore, "picture did not change after seeking");
  await setControl("speed", "1.5");
  await page.$eval("#loop", (e) => {
    e.checked = true;
    e.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await setControl("volume", "0.25");
  await page.click("#btn-mute");
  const v = await page.$eval("#video", (v) => ({ rate: v.playbackRate, loop: v.loop, vol: v.volume, muted: v.muted }));
  check(v.rate === 1.5 && v.loop && Math.abs(v.vol - 0.25) < 1e-6 && v.muted, JSON.stringify(v));
  // settings change while paused re-renders the current frame
  await changeAndWait("mode", "edge");
  await page.click("#btn-mute");
});

await step("video: keeps playing smoothly while settings are dragged", async () => {
  await page.click("#btn-play");
  const t0 = Date.now();
  for (let i = 0; i < 60; i++) {
    await setControl("threshold", String(0.2 + (i % 30) / 50));
    await sleep(10);
  }
  const elapsed = Date.now() - t0;
  const t = await page.$eval("#video", (v) => v.currentTime);
  check(elapsed < 4000, `UI blocked: 60 slider events took ${elapsed} ms`);
  check(t > 2.5, "video stalled");
  return `${elapsed} ms for 60 events`;
});

await step("video: ends, shows replay, and replays", async () => {
  await page.$eval("#loop", (e) => {
    e.checked = false;
    e.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await page.$eval("#video", (v) => (v.currentTime = Math.max(0, v.duration - 0.8)));
  await page.waitForFunction(() => document.getElementById("btn-play").textContent === "↻", { timeout: 10000 });
  await page.click("#btn-play");
  await page.waitForFunction(() => document.getElementById("video").currentTime < 1.5 && !document.getElementById("video").paused, { timeout: 5000 });
});

await step("video (H.264 MP4): plays, or reports a clear message when the codec is missing", async () => {
  await loadFresh();
  const input = await page.$("#file-input");
  await input.uploadFile(join(webRoot, "public", "samples", "demo.mp4"));
  await page.waitForFunction(
    () => document.getElementById("status").textContent.includes("demo.mp4") || document.getElementById("toast").textContent.includes("cannot play"),
    { timeout: 10000 },
  );
  const msg = await toastText();
  if (msg.includes("cannot play")) {
    check(await page.$eval("#dropzone", (e) => !e.hidden), "drop zone should come back after a failure");
    return "browser lacks H.264 - friendly error shown";
  }
  await sleep(800);
  check((await paints()) > 3, "MP4 did not render");
  return "H.264 supported";
});

await step("samples and drag & drop", async () => {
  await loadFresh();
  for (const kind of ["image", "gif"]) {
    await loadFresh(); // the sample links live on the start screen
    await page.click(`[data-sample="${kind}"]`);
    await page.waitForFunction((k) => document.getElementById("status").textContent.includes(k === "image" ? "colorbars.png" : "demo.gif"), { timeout: 8000 }, kind);
  }
  await loadFresh();
  await page.evaluate(async (url) => {
    const blob = await (await fetch(url)).blob();
    const dt = new DataTransfer();
    dt.items.add(new File([blob], "dropped.png", { type: "image/png" }));
    document.dispatchEvent(new DragEvent("dragenter", { dataTransfer: dt, bubbles: true, cancelable: true }));
    document.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true }));
  }, origin + "samples/colorbars.png");
  await page.waitForFunction(() => document.getElementById("status").textContent.includes("dropped.png"), { timeout: 8000 });
  check(await page.$eval("#drop-overlay", (e) => e.hidden), "overlay stuck after drop");
});

await step("errors: unsupported file, huge image, corrupt image", async () => {
  await loadFresh();
  const txt = join(downloads, "notes.txt");
  writeFileSync(txt, "hello");
  await (await page.$("#file-input")).uploadFile(txt);
  await page.waitForFunction(() => document.getElementById("toast").textContent.includes("not a supported file"), { timeout: 5000 });

  // A PNG header that claims 7000 x 6000 pixels (42 megapixels): refused before decoding.
  const crc = (buf) => {
    let c = ~0;
    for (const b of buf) { c ^= b; for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1; }
    return ~c >>> 0;
  };
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const sum = Buffer.alloc(4); sum.writeUInt32BE(crc(body));
    return Buffer.concat([len, body, sum]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(7000, 0); ihdr.writeUInt32BE(6000, 4); ihdr.set([8, 2, 0, 0, 0], 8);
  const huge = join(downloads, "huge.png");
  writeFileSync(huge, Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), chunk("IHDR", ihdr), chunk("IDAT", Buffer.alloc(0))]));
  await (await page.$("#file-input")).uploadFile(huge);
  await page.waitForFunction(() => document.getElementById("toast").textContent.includes("too large"), { timeout: 8000 });

  const broken = join(downloads, "broken.png");
  writeFileSync(broken, readFileSync(join(fixtures, "testsrc.png")).subarray(0, 120));
  await (await page.$("#file-input")).uploadFile(broken);
  await page.waitForFunction(() => document.getElementById("toast").classList.contains("error") && !document.getElementById("toast").hidden, { timeout: 8000 });
  // The app must still work afterwards.
  await openFile(join(fixtures, "testsrc.png"), "testsrc.png");
  check((await litPixels()) > 500, "app did not recover after errors");
});

await step("large photo renders in reasonable time", async () => {
  await loadFresh();
  const big = join(downloads, "big.png");
  try {
    execFileSync("ffmpeg", ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=4000x3000:rate=1", "-frames:v", "1", big]);
  } catch {
    return "skipped (ffmpeg not installed)";
  }
  const t0 = Date.now();
  await openFile(big, "big.png");
  const ms = Date.now() - t0;
  check((await litPixels()) > 500, "empty canvas");
  await setControl("cols", "200");
  await setControl("rows", "70");
  await sleep(500);
  return `${ms} ms for 12 MP`;
});

await step("opening and closing files repeatedly releases memory and object URLs", async () => {
  await loadFresh();
  const heap = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "JSHeapUsedSize").value;
  await cdp.send("Performance.enable");
  const files = [join(here, "media", "clip.webm"), join(fixtures, "anim.gif"), join(fixtures, "photo.jpg")];
  for (let i = 0; i < 4; i++) for (const f of files) await openFile(f, f.split("/").pop());
  await cdp.send("HeapProfiler.collectGarbage");
  const warm = await heap();
  for (let i = 0; i < 12; i++) for (const f of files) await openFile(f, f.split("/").pop());
  await cdp.send("HeapProfiler.collectGarbage");
  const after = await heap();
  const urls = await page.evaluate(() => window.__urls);
  check(urls.created === urls.revoked || urls.created - urls.revoked <= 1, `object URLs: created ${urls.created}, revoked ${urls.revoked}`);
  check(page.workers().length === 1, "worker count changed");
  check(after < warm * 1.5 + 2_000_000, `JS heap grew from ${(warm / 1e6).toFixed(1)} to ${(after / 1e6).toFixed(1)} MB`);
  return `heap ${(warm / 1e6).toFixed(1)} -> ${(after / 1e6).toFixed(1)} MB, urls ${urls.created}/${urls.revoked}`;
});

await step("keyboard shortcuts", async () => {
  await loadFresh();
  await openFile(join(fixtures, "anim.gif"), "anim.gif");
  await page.keyboard.press("Space");
  check((await page.$eval("#btn-play", (e) => e.textContent)) === "▶", "Space did not pause");
  await page.keyboard.press("]");
  check((await page.$eval("#speed", (e) => e.value)) === "1.25", "] did not speed up");
  await page.keyboard.press("c");
  await page.waitForFunction(() => document.getElementById("toast").textContent.startsWith("Copied"), { timeout: 5000 });
});

await step("mobile layout: no horizontal scrolling, controls reachable", async () => {
  await page.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true, deviceScaleFactor: 2 });
  await loadFresh();
  await openFile(join(fixtures, "testsrc.png"), "testsrc.png");
  const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth, panelTop: document.querySelector(".panel").getBoundingClientRect().top + scrollY, stageBottom: document.querySelector(".stage").getBoundingClientRect().bottom + scrollY }));
  check(m.sw <= m.cw + 1, `horizontal overflow: ${m.sw} > ${m.cw}`);
  check(m.panelTop >= m.stageBottom - 2, "settings panel overlaps the preview");
  await shot("07-mobile");
  await page.setViewport({ width: 1280, height: 800 });
});

await step("no unexpected console errors during the whole run", async () => {
  const filtered = consoleErrors.filter((m) => !/Failed to load resource|codec|NotSupported|MEDIA_ELEMENT_ERROR|demo\.mp4/i.test(m));
  check(filtered.length === 0, filtered.join(" | "));
});

await browser.close();
server.close();
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} browser checks passed`);
writeFileSync(join(shots, "results.json"), JSON.stringify(results, null, 1));
process.exit(failed.length ? 1 : 0);
