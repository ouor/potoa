import { expect, test } from "vitest";
import { conditionsText, knownOf } from "./query";

test("a condition that lost its name leaves the others tied as before", () => {
  const text = (...parts: [string, "+" | "또는" | null][]) =>
    conditionsText(knownOf(parts.map(([label, joiner]) => ({ label, joiner }))));
  expect(text(["첫째", null], ["바다", "+"], ["산", "또는"])).toBe("첫째 + 바다 또는 산");
  expect(text(["첫째", null], ["…", "+"], ["산", "또는"])).toBe("첫째 + 산");
  expect(text(["바다", null], ["…", "또는"], ["산", "또는"])).toBe("바다 또는 산");
  expect(text(["…", null], ["산", "또는"])).toBe("산");
  expect(text(["…", null])).toBe("");
});
