// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { copyText, downloadText, exportFilename } from "../src/exporter";

describe("copyText", () => {
  it("uses the async clipboard when available", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    await copyText("⣿", document, { writeText });
    expect(writeText).toHaveBeenCalledWith("⣿");
  });

  it("falls back to a temporary textarea when the clipboard is denied", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    const execCommand = vi.fn((cmd: string) => {
      expect(cmd).toBe("copy");
      const area = document.querySelector("textarea");
      expect(area?.value).toBe("⠁⠃");
      return true;
    });
    (document as unknown as { execCommand: unknown }).execCommand = execCommand;
    await copyText("⠁⠃", document, { writeText });
    expect(execCommand).toHaveBeenCalledOnce();
    expect(document.querySelector("textarea")).toBeNull(); // cleaned up
  });

  it("falls back when there is no clipboard at all, and reports failure", async () => {
    (document as unknown as { execCommand: unknown }).execCommand = () => false;
    await expect(copyText("x", document, undefined)).rejects.toThrow(/refused to copy/);
    expect(document.querySelector("textarea")).toBeNull();
  });
});

describe("exportFilename", () => {
  it("derives a safe name from the source file", () => {
    expect(exportFilename("photo.png", "braille", "txt")).toBe("photo-braille.txt");
    expect(exportFilename("my movie (1).mp4", "braille", "html")).toBe("my_movie_1-braille.html");
    expect(exportFilename("archive.tar.gz", "braille", "txt")).toBe("archive.tar-braille.txt");
    expect(exportFilename(null, "braille", "txt")).toBe("bte-braille.txt");
    expect(exportFilename("日本語 写真.png", "braille", "txt")).toBe("日本語_写真-braille.txt");
    expect(exportFilename("!!!.png", "braille", "txt")).toBe("bte-braille.txt");
    expect(exportFilename(".hidden", "braille", "txt")).toBe("bte-braille.txt"); // a dotfile has no stem
    expect(exportFilename("..\\evil.png", "braille", "txt")).not.toContain("\\");
  });
});

describe("downloadText", () => {
  it("creates, clicks and removes a link, then revokes the URL later", () => {
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      expect(this.download).toBe("a-braille.txt");
      expect(this.href).toBe("blob:fake");
      expect(document.body.contains(this)).toBe(true);
    });
    const blobs: Blob[] = [];
    const deferred: Array<() => void> = [];
    const revoke = vi.fn();
    downloadText("a-braille.txt", "⣿\n", "text/plain", {
      doc: document,
      createObjectURL: (b) => {
        blobs.push(b);
        return "blob:fake";
      },
      revokeObjectURL: revoke,
      defer: (fn) => deferred.push(fn),
    });
    expect(click).toHaveBeenCalledOnce();
    expect(document.querySelector("a[download]")).toBeNull();
    expect(blobs[0]!.type).toBe("text/plain;charset=utf-8");
    expect(blobs[0]!.size).toBe(new TextEncoder().encode("⣿\n").length);
    expect(revoke).not.toHaveBeenCalled();
    deferred[0]!();
    expect(revoke).toHaveBeenCalledWith("blob:fake");
    click.mockRestore();
  });
});
