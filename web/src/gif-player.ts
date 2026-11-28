// GIF playback timing, independent of the DOM so it can be unit-tested.

export type LoopMode = "once" | "forever" | { times: number };

/** Loop behaviour requested by the file (null = no loop extension). */
export function loopModeFromFile(loopCount: number | null): LoopMode {
  if (loopCount === null) return "once";
  if (loopCount === 0) return "forever";
  return { times: loopCount };
}

export const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2] as const;

export interface TickResult {
  index: number;
  /** The frame to show differs from the previous tick. */
  changed: boolean;
  /** Playback reached the end and stopped. */
  ended: boolean;
}

/** Longest real-time step applied at once, so a background tab does not fast-forward. */
const MAX_STEP_SECONDS = 0.25;

export class GifPlayer {
  private starts: number[] = [];
  private total = 0;
  private position = 0;
  private lastNow: number | null = null;
  private repeatsLeft = 0;
  index = 0;
  playing = false;
  ended = false;
  speed = 1;
  loop: LoopMode;

  constructor(
    private readonly durations: readonly number[],
    loop: LoopMode,
  ) {
    let t = 0;
    for (const d of durations) {
      this.starts.push(t);
      t += Math.max(0, d);
    }
    this.total = t;
    this.loop = loop;
    this.repeatsLeft = typeof loop === "object" ? loop.times : 0;
  }

  get frameCount(): number {
    return this.durations.length;
  }

  get duration(): number {
    return this.total;
  }

  /** Current animation time in seconds. */
  get time(): number {
    return this.position;
  }

  private frameAt(position: number): number {
    for (let i = this.starts.length - 1; i >= 0; i--) {
      if (this.starts[i]! <= position) return i;
    }
    return 0;
  }

  play(now: number): void {
    if (this.ended) {
      // Replay from the start.
      this.position = 0;
      this.index = 0;
      this.ended = false;
      if (typeof this.loop === "object") this.repeatsLeft = this.loop.times;
    }
    this.playing = true;
    this.lastNow = now;
  }

  pause(): void {
    this.playing = false;
    this.lastNow = null;
  }

  toggle(now: number): void {
    if (this.playing) this.pause();
    else this.play(now);
  }

  setSpeed(speed: number): void {
    this.speed = speed;
  }

  setLoop(loop: LoopMode): void {
    this.loop = loop;
    this.repeatsLeft = typeof loop === "object" ? loop.times : 0;
  }

  seekFrame(index: number): number {
    const i = Math.max(0, Math.min(this.frameCount - 1, Math.round(index)));
    this.index = i;
    this.position = this.starts[i] ?? 0;
    this.ended = false;
    return i;
  }

  step(delta: number): number {
    this.pause();
    const count = this.frameCount;
    return this.seekFrame((((this.index + delta) % count) + count) % count);
  }

  /** Advances to `now` (milliseconds, e.g. from requestAnimationFrame). */
  tick(now: number): TickResult {
    const before = this.index;
    if (!this.playing || this.total <= 0 || this.frameCount <= 1) {
      this.lastNow = this.playing ? now : null;
      return { index: this.index, changed: false, ended: this.ended };
    }
    const last = this.lastNow ?? now;
    this.lastNow = now;
    const dt = Math.min(MAX_STEP_SECONDS, Math.max(0, (now - last) / 1000)) * this.speed;
    this.position += dt;

    while (this.position >= this.total) {
      if (this.loop === "forever") {
        this.position -= this.total;
      } else if (typeof this.loop === "object" && this.repeatsLeft > 0) {
        this.repeatsLeft--;
        this.position -= this.total;
      } else {
        this.position = this.starts[this.frameCount - 1] ?? 0;
        this.index = this.frameCount - 1;
        this.playing = false;
        this.ended = true;
        this.lastNow = null;
        return { index: this.index, changed: this.index !== before, ended: true };
      }
    }
    this.index = this.frameAt(this.position);
    return { index: this.index, changed: this.index !== before, ended: false };
  }
}
