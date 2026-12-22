import type { Tag, TagValue } from "$lib/api";
import { expect, test } from "vitest";
import { reviewName, reviewQuestion } from "./review-words";

const tag = (name: string, builtin: string | null, edited = false) =>
  ({ name, builtin, edited }) as Tag;
const value = (key: string, label: string, role: TagValue["role"]) =>
  ({ key, label, role }) as TagValue;

test("built-in tags have their own questions, others are asked by name", () => {
  const yes = value("true", "예", "yes");
  expect(reviewQuestion(tag("음식", "food"), yes)).toBe("음식 사진인가요?");
  expect(reviewQuestion(tag("음식", "food", true), yes)).toBe("‘음식’이 맞나요?");
  expect(reviewQuestion(tag("자전거", null), yes)).toBe("‘자전거’가 맞나요?");
  expect(reviewQuestion(tag("장소 종류", "venue"), value("sea", "바다", "normal"))).toBe(
    "바다가 맞나요?",
  );
});

test("a no is named after its tag", () => {
  expect(reviewName(tag("음식", "food"), value("false", "아니오", "no"))).toBe("음식 아님");
});
