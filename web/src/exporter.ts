// Copy and download helpers.

export interface ClipboardLike {
  writeText(text: string): Promise<void>;
}

/**
 * Copies text to the clipboard. Uses the async Clipboard API when it is
 * available (secure contexts) and a hidden textarea + execCommand otherwise.
 */
export async function copyText(
  text: string,
  doc: Document = document,
  clipboard: ClipboardLike | undefined = typeof navigator !== "undefined" ? navigator.clipboard : undefined,
): Promise<void> {
  if (clipboard) {
    try {
      await clipboard.writeText(text);
      return;
    } catch {
      // Permission denied or document not focused: try the legacy path.
    }
  }
  const area = doc.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.cssText = "position:fixed;top:0;left:0;opacity:0;pointer-events:none";
  doc.body.appendChild(area);
  try {
    area.select();
    if (!doc.execCommand("copy")) throw new Error("the browser refused to copy");
  } finally {
    area.remove();
  }
}

/**
 * `name.png` + `braille` + `txt` -> `name-braille.txt` (original extension
 * dropped). Letters and digits of any script are kept; anything that is
 * unsafe in a file name becomes `_`.
 */
export function exportFilename(sourceName: string | null, suffix: string, ext: string): string {
  const stem = (sourceName ?? "").replace(/\.[^./\\]+$/, "");
  const safe = stem.replace(/[^\p{L}\p{N}._-]+/gu, "_").replace(/^[_.]+|[_.]+$/g, "");
  return `${safe || "bte"}-${suffix}.${ext}`;
}

export interface DownloadDeps {
  doc: Document;
  createObjectURL: (blob: Blob) => string;
  revokeObjectURL: (url: string) => void;
  /** Called to release the URL later; defaults to setTimeout. */
  defer: (fn: () => void) => void;
}

function defaultDeps(): DownloadDeps {
  return {
    doc: document,
    createObjectURL: (b) => URL.createObjectURL(b),
    revokeObjectURL: (u) => URL.revokeObjectURL(u),
    defer: (fn) => void setTimeout(fn, 10_000),
  };
}

/** Saves text as a file via a temporary object URL (revoked afterwards). */
export function downloadText(
  filename: string,
  text: string,
  mime: string,
  deps: DownloadDeps = defaultDeps(),
): void {
  const url = deps.createObjectURL(new Blob([text], { type: `${mime};charset=utf-8` }));
  const a = deps.doc.createElement("a");
  a.href = url;
  a.download = filename;
  a.rel = "noopener";
  a.style.display = "none";
  deps.doc.body.appendChild(a);
  a.click();
  a.remove();
  deps.defer(() => deps.revokeObjectURL(url));
}
