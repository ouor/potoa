import { expect, test } from "vitest";
import type { Suggestion } from "$lib/api";
import { conditionsText, knownOf, searchExamples } from "./query";

test("a condition that lost its name leaves the others tied as before", () => {
  const text = (...parts: [string, "+" | "또는" | null][]) =>
    conditionsText(knownOf(parts.map(([label, joiner]) => ({ label, joiner }))));
  expect(text(["첫째", null], ["바다", "+"], ["산", "또는"])).toBe("첫째 + 바다 또는 산");
  expect(text(["첫째", null], ["…", "+"], ["산", "또는"])).toBe("첫째 + 산");
  expect(text(["바다", null], ["…", "또는"], ["산", "또는"])).toBe("바다 또는 산");
  expect(text(["…", null], ["산", "또는"])).toBe("산");
  expect(text(["…", null])).toBe("");
});

test("the examples of the search name only what finds a photo", () => {
  const value = (id: number, label: string, photos: number): Suggestion => ({
    target: { type: "value", value: { tag: 0, value: id } },
    label,
    photos,
  });
  const year: Suggestion = {
    target: { type: "date", from: "2019", to: "2019" },
    label: "2019년",
    photos: 3,
  };
  const items = [value(1, "음식", 4), value(2, "스크린샷", 0), value(3, "실외", 9), year];
  expect(searchExamples(items, [], true)).toEqual(["장소", "음식", "2019년"]);
  expect(searchExamples([], [], false)).toEqual([]);
});
