import { expect, test } from "vitest";
import type { BlockedFile, SaveRun } from "$lib/api";
import { hintsFor, leftAsIs, notReached, reasonCounts, saveResult } from "./save-words";

const blocked = (code: BlockedFile["code"], files: number): BlockedFile[] =>
  Array.from({ length: files }, (_, i) => ({ file: null, path: `D:\\${i}.jpg`, code }));
const run = (change: Partial<SaveRun>): SaveRun => ({
  id: 1,
  startedAt: 0,
  options: { humanOnly: false, googleDescription: false, includePeople: false },
  target: { type: "allChanges" },
  status: "done",
  planned: 100,
  saved: 100,
  skipped: [],
  failed: [],
  retryable: 0,
  longDescriptions: 0,
  restored: 0,
  restoredAt: null,
  restoreSkipped: [],
  restoreWaiting: 0,
  canRestore: true,
  ...change,
});

test("a result counts what was saved, what failed and what was not reached", () => {
  expect(saveResult(run({})).title).toBe("파일 100개에 저장했어요");
  const partly = run({
    saved: 60,
    failed: blocked("fileInUse", 3),
    skipped: blocked("fileReadOnly", 2),
  });
  expect(notReached(partly)).toBe(35);
  expect(saveResult(partly).text).toBe(
    "5개는 저장하지 못했어요. 35개는 저장하기 전에 멈췄어요. 이 파일들은 저장하기 전 그대로예요",
  );
  expect(saveResult(run({ saved: 0, planned: 2, failed: blocked("fileInUse", 2) })).title).toBe(
    "파일에 저장하지 못했어요",
  );
});

test("reasons are counted, the most frequent first, each with its way out", () => {
  const files = [...blocked("fileInUse", 4), ...blocked("fileReadOnly", 19)];
  expect(reasonCounts(files)).toBe("읽기 전용\u00a019개, 다른 프로그램이 사용 중\u00a04개");
  expect(hintsFor(files)).toHaveLength(2);
});

test("what was not taken back says why", () => {
  const files = [
    ...blocked("fileChanged", 3),
    ...blocked("formatUnsupported", 1),
    ...blocked("fileCorrupt", 1),
    ...blocked("recordUnreadable", 1),
  ];
  expect(leftAsIs(files)).toEqual([
    "3개는 저장한 뒤에 바뀌어서 그대로 뒀어요",
    "2개는 사진 안의 다른 정보를 잃을 수 있어서 그대로 뒀어요",
    "1개는 저장 기록을 읽을 수 없어서 그대로 뒀어요",
  ]);
});
