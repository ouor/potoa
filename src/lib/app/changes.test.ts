import { expect, test } from "vitest";
import { undoneText } from "./changes";

test("undo says what it took back", () => {
  expect(undoneText({ kind: "dates", count: 3 })).toBe("사진 3장의 날짜를 되돌렸어요");
  expect(undoneText({ kind: "tagEnabled", count: 1 })).toBe("태그 켜기·끄기를 되돌렸어요");
});
