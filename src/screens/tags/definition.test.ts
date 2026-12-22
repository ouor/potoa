import { expect, test } from "vitest";
import type { Tag, TagDefinition } from "$lib/api";
import { NONE, problemsIn, problemsOf, sameQuestion } from "./definition";

const choice = (name: string, labels: string[]): TagDefinition => ({
  name,
  kind: "choice",
  scope: "ordinaryPhotos",
  question: "무엇인가?",
  values: labels.map((label) => ({ label, criterion: "" })),
});
const sea = {
  id: 1,
  builtin: "venue",
  name: "장소 종류",
  values: [{ id: 11, label: "바다", role: "normal" }],
} as Tag;

test("names and values are checked like in the app", () => {
  const of = (name: string, labels = ["비", "눈"]) => problemsOf(choice(name, labels), [sea]);
  expect(of("날씨")).toEqual({});
  expect(of("").name).toBe("이름을 적어 주세요");
  expect(of("바다").name).toBe("이미 있는 이름이에요");
  expect(of("비;눈").name).toBe("쉼표와 세미콜론은 쓸 수 없어요");
  expect(of("가".repeat(21)).name).toBe("20자까지 쓸 수 있어요");
  expect(of("🚲".repeat(17)).name).toContain("너무 길어요");
  expect(of("날씨", ["비", "날씨"])["values.1"]).toBe("이미 있는 이름이에요");
  expect(of("날씨", ["비", "해당 없음"]).values).toContain("2개 이상");
});

test("criteria of a yes/no tag come in pairs", () => {
  const yesNo: TagDefinition = { ...choice("자전거", []), kind: "yesNo" };
  expect(problemsOf(yesNo, [])).toEqual({});
  const half = { ...yesNo, values: [{ label: "예", criterion: "탄다" }] };
  expect(problemsOf(half, [])["values.1.criterion"]).toContain("둘 다");
});

test("a new name alone needs no new trial", () => {
  const before = choice("날씨", ["비", "눈"]);
  expect(sameQuestion(before, { ...before, name: "하늘" })).toBe(true);
  expect(sameQuestion(before, { ...before, question: "하늘은 어떤가?" })).toBe(false);
});

test("a refusal by the app lands at its field", () => {
  const error = { code: "invalidInput", detail: "inUse", field: "values.0" } as const;
  expect(problemsIn(error)?.["values.0"]).toContain("직접 확인한");
  expect(problemsIn({ code: "internal", detail: "" })).toBeNull();
});

test("texts that are too long together are told with how much, before and after asking", () => {
  const long = choice("날씨", ["비", "눈", "맑음", "흐림", "안개", "바람"]);
  long.values.forEach((value) => (value.criterion = "가".repeat(200)));
  expect(problemsOf(long, []).together).toContain(`${"무엇인가?".length + NONE.length}자를`);
  long.question = "";
  long.values[0] = { label: "비", criterion: "" };
  expect(problemsOf(long, []).together).toBeUndefined();
  const error = { code: "invalidInput", field: "values", detail: "tooLongTogether" } as const;
  expect(problemsIn(error)).toEqual({ together: expect.stringContaining("너무 길어요") });
});
