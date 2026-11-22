#!/usr/bin/env python3
"""Interactive smoke test: runs `bte play` inside a pseudo-terminal (Linux/macOS).

Needs FFmpeg and the media from scripts/make-test-media.sh:

    scripts/make-test-media.sh test-media
    cargo build --release
    python3 scripts/pty_smoke.py target/release/bte test-media

It drives the real player with key presses and checks that playback ends
normally and that the terminal is restored (alternate screen left, cursor
shown). Audio is disabled so the test also runs on machines without sound.
"""
import os
import re
import signal
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pty_run import run, summarize  # noqa: E402

def check(name, ok, detail=""):
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}")
    return ok

def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    bte, media = sys.argv[1], sys.argv[2]
    video = os.path.join(media, "cfr_audio.mp4")
    gif = os.path.join(media, "testsrc.gif")
    ok = True

    out, code, dur = run([bte, "play", video, "--no-audio", "--stats"], [], 30)
    s = summarize(out, code, dur)
    ok &= check("plays to the end", code == 0 and 9 < dur < 14, f"({dur:.1f}s)")
    ok &= check("terminal restored", s["alt_leave"] and s["cursor_show"])

    keys = [(1.0, b" "), (2.0, b" "), (2.5, b"\x1b[C"), (3.5, b"]"), (4.0, b"0"), (5.0, b"q")]
    out, code, dur = run([bte, "play", video, "--no-audio"], keys, 30)
    s = summarize(out, code, dur)
    ok &= check("keys: pause/seek/speed/quit", code == 0 and dur < 8, f"({dur:.1f}s)")
    ok &= check("terminal restored after quit", s["alt_leave"] and s["cursor_show"])

    out, code, dur = run([bte, "play", gif, "--no-audio"], [(2.0, b"q")], 15)
    s = summarize(out, code, dur)
    ok &= check("gif loops until quit", code == 0 and dur < 4)

    for name, sig in (("SIGINT", signal.SIGINT), ("SIGTERM", signal.SIGTERM)):
        out, code, dur = run([bte, "play", video, "--no-audio"], [(1.0, ("signal", sig))], 15)
        s = summarize(out, code, dur)
        ok &= check(f"{name} exits cleanly", code == 0 and s["alt_leave"] and s["cursor_show"])

    out, code, dur = run([bte, "play", video, "--no-audio"], [(1.5, ("resize", 30, 100)), (3.0, b"q")], 30)
    txt = out.decode("utf-8", "replace")
    ok &= check("terminal resize is applied", "100x29" in txt)

    sys.exit(0 if ok else 1)

if __name__ == "__main__":
    main()
