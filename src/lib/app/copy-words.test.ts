import { expect, test } from "vitest";
import type { CopyPreview, CopyRun } from "$lib/api";
import { sizeText } from "$lib/text";
import { copyHints, copyReason, copyResult, placeProblem, uncopied } from "./copy-words";

const run: CopyRun = {
  id: 1,
  job: 1,
  isOpen: false,
  startedAt: 0,
  folder: "C:\\Users\\me\\Desktop\\바다 2019년",
  photos: 15,
  copied: 15,
  undated: 0,
  uploads: null,
  failed: [],
  retryable: 0,
};

test("the result tells what was copied, what could not be and what was not reached", () => {
  expect(copyResult(run)).toEqual({ title: "15장을 복사했어요", text: "" });
  const failed: CopyRun["failed"] = [
    { photo: 1, code: "fileMissing" },
    { photo: 2, file: 2, path: "D:\\a.jpg", code: "fileReadOnly" },
  ];
  expect(copyResult({ ...run, copied: 13, failed }).text).toBe("2장은 복사하지 못했어요");
  expect(copyResult({ ...run, copied: 4 }).text).toBe("11장은 복사하기 전에 멈췄어요");
  expect(copyResult({ ...run, undated: 2 }).text).toMatch(/^2장은 파일의 만든 날짜나/);
  expect(copyResult({ ...run, copied: 0 }).title).toBe("복사하기 전에 멈췄어요");
  // The list needs a different name for each, also for photos without a file.
  expect(uncopied({ ...run, failed }).map(({ path }) => path)).toEqual([
    "파일이 없는 사진 1",
    "D:\\a.jpg",
  ]);
});

test("a photo that may not be read is not called read-only", () => {
  expect(copyReason("fileReadOnly")).toBe("이 파일을 읽을 권한이 없어요");
  const file = { path: "D:\\a.jpg", file: 1, code: "fileReadOnly" as const };
  expect(copyHints([file]).join()).not.toContain("읽기 전용");
});

test("too little space names both sizes", () => {
  const preview: CopyPreview = {
    id: 1,
    photos: 15,
    unsure: 0,
    bytes: 48.2e6,
    place: "E:\\",
    name: "바다",
    freeBytes: 1.2e6,
    problem: "diskFull",
  };
  expect(placeProblem("diskFull", preview).text).toContain("48MB가 필요한데 1.2MB 남았어요");
  expect([0, 9.96e6, 999.6e6, 212e9].map(sizeText)).toEqual(["0.1MB", "10MB", "1.0GB", "212GB"]);
});
