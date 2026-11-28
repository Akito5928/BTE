// The web renderer must produce exactly what the command-line player prints.
// Goldens are made by the real `bte render` binary (scripts/gen-web-golden.mjs).

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { RenderSettings } from "../src/settings";
import { createTestEngine, fixtureBytes, goldenPath } from "./helpers";

interface Case {
  name: string;
  input: string;
  settings: RenderSettings;
  depth: "truecolor" | "256" | "16" | "mono";
  frame?: number;
}

const cases: Case[] = JSON.parse(readFileSync(goldenPath("cases.json"), "utf8"));

describe("CLI / web parity", () => {
  it("has a meaningful number of cases", () => {
    expect(cases.length).toBeGreaterThanOrEqual(40);
  });

  for (const c of cases) {
    it(`${c.name} is identical to the terminal player's output`, async () => {
      const engine = createTestEngine();
      try {
        await engine.setSettings(c.settings);
        await engine.load(fixtureBytes(c.input));
        await engine.renderFrame(c.frame ?? 0);
        const ansi = await engine.exportAnsi(c.depth);
        const golden = readFileSync(goldenPath(`${c.name}.ans`), "utf8");
        expect(ansi).toBe(golden);
      } finally {
        engine.dispose();
      }
    });
  }
});
