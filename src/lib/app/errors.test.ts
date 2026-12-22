import { expect, test } from "vitest";
import { diskFullWords } from "./errors";

test("a full disk names the drive and the space only when they are known", () => {
  expect(diskFullWords({ drive: "C:", missing: 1.2e9 })).toEqual({
    title: "저장 공간이 1.2GB 모자라서 멈췄어요",
    help: "C 드라이브를 비운 뒤 다시 시도하세요",
  });
  expect(diskFullWords({ drive: "D:", missing: 1000 }).title).toContain("0.1GB");
  expect(diskFullWords({ drive: "D:", missing: null }).title).toContain("부족해서");
  expect(diskFullWords(null)).toEqual({
    title: "저장 공간이 부족해서 멈췄어요",
    help: "저장 공간을 비운 뒤 다시 시도하세요",
  });
});
