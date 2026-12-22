import { expect, test } from "vitest";
import { bestFit, fitAll } from "./review-layout";

test("fills the view without going over it", () => {
  for (const [width, height] of [
    [900, 430],
    [1032, 530],
    [1672, 810],
  ] as const) {
    const fit = bestFit(width, height);
    const rows = Math.ceil(fit.count / fit.columns);
    expect(fit.columns * fit.width + 8 * (fit.columns - 1)).toBeLessThanOrEqual(width);
    expect(rows * fit.height + 8 * (rows - 1)).toBeLessThanOrEqual(height);
    expect(fit.count).toBeGreaterThanOrEqual(15);
    expect(fit.count).toBeLessThanOrEqual(30);
  }
});

test("few photos get large tiles", () => {
  expect(bestFit(1032, 530, 3).width).toBeGreaterThan(bestFit(1032, 530).width);
});

test("photos on screen stay when the window gets smaller", () => {
  expect(fitAll(700, 300, 24).count).toBe(24);
});
