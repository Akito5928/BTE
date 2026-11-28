import { describe, expect, it } from "vitest";
import { GifPlayer, loopModeFromFile } from "../src/gif-player";

const ms = (s: number) => s * 1000;

describe("loop mode from the file", () => {
  it("maps the loop count", () => {
    expect(loopModeFromFile(null)).toBe("once");
    expect(loopModeFromFile(0)).toBe("forever");
    expect(loopModeFromFile(3)).toEqual({ times: 3 });
  });
});

describe("GifPlayer", () => {
  const frames = [0.1, 0.2, 0.1, 0.1]; // starts 0, .1, .3, .4; total .5

  it("shows frames for exactly their display time", () => {
    const p = new GifPlayer(frames, "once");
    p.play(0);
    expect(p.tick(ms(0.05)).index).toBe(0);
    expect(p.tick(ms(0.1)).index).toBe(1);
    expect(p.tick(ms(0.29)).index).toBe(1);
    expect(p.tick(ms(0.31)).index).toBe(2);
    expect(p.tick(ms(0.45)).index).toBe(3);
  });

  it("reports whether the frame changed", () => {
    const p = new GifPlayer(frames, "once");
    p.play(0);
    expect(p.tick(ms(0.02)).changed).toBe(false);
    expect(p.tick(ms(0.11)).changed).toBe(true);
    expect(p.tick(ms(0.12)).changed).toBe(false);
  });

  it("plays once and stops on the last frame", () => {
    const p = new GifPlayer(frames, "once");
    p.play(0);
    let r = p.tick(ms(0.2));
    for (let t = 0.4; t <= 0.7; t += 0.2) r = p.tick(ms(t));
    expect(r.ended).toBe(true);
    expect(r.index).toBe(3);
    expect(p.playing).toBe(false);
    expect(p.ended).toBe(true);
  });

  it("loops forever", () => {
    const p = new GifPlayer(frames, "forever");
    p.play(0);
    for (let t = 0.2; t <= 2.0; t += 0.2) p.tick(ms(t));
    expect(p.ended).toBe(false);
    expect(p.playing).toBe(true);
    expect(p.index).toBeGreaterThanOrEqual(0);
  });

  it("repeats a finite number of times", () => {
    const p = new GifPlayer([0.1, 0.1], { times: 2 }); // plays 3 times, 0.6 s
    p.play(0);
    let now = 0;
    let ended = false;
    for (let i = 0; i < 40 && !ended; i++) {
      now += 50;
      ended = p.tick(now).ended;
    }
    expect(ended).toBe(true);
    expect(now / 1000).toBeGreaterThan(0.55);
    expect(now / 1000).toBeLessThan(0.8);
  });

  it("scales with the speed", () => {
    const fast = new GifPlayer([0.1, 0.1, 0.1, 0.1], "forever");
    fast.setSpeed(2);
    fast.play(0);
    expect(fast.tick(ms(0.1)).index).toBe(2); // 0.1 s real = 0.2 s animation
    const slow = new GifPlayer([0.1, 0.1, 0.1, 0.1], "forever");
    slow.setSpeed(0.5);
    slow.play(0);
    expect(slow.tick(ms(0.15)).index).toBe(0); // 0.075 s animation
  });

  it("pauses without losing the position and resumes from it", () => {
    const p = new GifPlayer(frames, "forever");
    p.play(0);
    p.tick(ms(0.15));
    p.pause();
    expect(p.tick(ms(5)).changed).toBe(false);
    expect(p.index).toBe(1);
    p.play(ms(10));
    expect(p.tick(ms(10.02)).index).toBe(1);
    expect(p.tick(ms(10.2)).index).toBe(2);
  });

  it("does not fast-forward after a long stall (background tab)", () => {
    const p = new GifPlayer([0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1], "forever");
    p.play(0);
    p.tick(ms(0.05));
    p.tick(ms(600)); // ten minutes later
    expect(p.time).toBeLessThanOrEqual(0.05 + 0.25 + 1e-9);
  });

  it("seeks and steps frames", () => {
    const p = new GifPlayer(frames, "once");
    p.play(0);
    expect(p.seekFrame(2)).toBe(2);
    expect(p.time).toBeCloseTo(0.3);
    expect(p.step(1)).toBe(3);
    expect(p.playing).toBe(false);
    expect(p.step(1)).toBe(0); // wraps
    expect(p.step(-1)).toBe(3);
    expect(p.seekFrame(99)).toBe(3);
    expect(p.seekFrame(-5)).toBe(0);
  });

  it("replays from the start after the end", () => {
    const p = new GifPlayer([0.1, 0.1], "once");
    p.play(0);
    p.tick(ms(0.2));
    p.tick(ms(0.4));
    expect(p.ended).toBe(true);
    p.play(ms(1));
    expect(p.ended).toBe(false);
    expect(p.index).toBe(0);
    expect(p.playing).toBe(true);
  });

  it("changing the loop mode takes effect", () => {
    const p = new GifPlayer([0.1, 0.1], "once");
    p.play(0);
    p.setLoop("forever");
    for (let t = 0.2; t < 3; t += 0.2) p.tick(ms(t));
    expect(p.ended).toBe(false);
  });

  it("copes with a single frame or zero duration", () => {
    const one = new GifPlayer([0.1], "forever");
    one.play(0);
    expect(one.tick(ms(1)).changed).toBe(false);
    const zero = new GifPlayer([0, 0], "forever");
    zero.play(0);
    expect(() => zero.tick(ms(1))).not.toThrow();
  });
});
