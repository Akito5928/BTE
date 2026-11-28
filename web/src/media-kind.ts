// Decides how a dropped file is handled.
//   gif           -> decoded by the BTE core (frames, delays, disposal)
//   image         -> decoded by the BTE core (PNG, JPEG, WebP, BMP; EXIF applied)
//   browser-image -> decoded by the browser (AVIF, SVG, ICO, ...) then rendered by the core
//   video         -> played by an HTMLVideoElement
//   unsupported   -> rejected with a message

export type MediaKind = "gif" | "image" | "browser-image" | "video" | "unsupported";

const VIDEO_EXTENSIONS = ["mp4", "m4v", "webm", "mkv", "mov", "ogv", "ogg", "avi", "3gp", "ts"];
const BROWSER_IMAGE_EXTENSIONS = ["avif", "svg", "ico", "tif", "tiff", "heic", "heif", "jfif", "apng"];

function startsWith(bytes: Uint8Array, magic: readonly number[], offset = 0): boolean {
  return magic.every((b, i) => bytes[offset + i] === b);
}

/** Classifies by magic bytes first, then MIME type, then file extension. */
export function classifyFile(name: string, mime: string, header: Uint8Array): MediaKind {
  const ascii = (from: number, to: number) => String.fromCharCode(...header.slice(from, to));
  if (ascii(0, 4) === "GIF8") return "gif";
  if (
    startsWith(header, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) ||
    startsWith(header, [0xff, 0xd8, 0xff]) ||
    ascii(0, 2) === "BM" ||
    (ascii(0, 4) === "RIFF" && ascii(8, 12) === "WEBP")
  ) {
    return "image";
  }
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  if (mime.startsWith("video/") || VIDEO_EXTENSIONS.includes(ext)) return "video";
  if (mime.startsWith("image/") || BROWSER_IMAGE_EXTENSIONS.includes(ext)) return "browser-image";
  return "unsupported";
}

/** Largest image / GIF file read into memory (the core decodes it in WebAssembly). */
export const MAX_IMAGE_FILE_BYTES = 100 * 1024 * 1024;
