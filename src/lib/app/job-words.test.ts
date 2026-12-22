import { expect, test } from "vitest";
import type { Job, JobsOverview } from "$lib/api";
import { announcement, jobWords } from "./job-words";

const job: Job = {
  id: 1,
  kind: "tags",
  status: "running",
  done: 4318,
  total: 14812,
  secondsLeft: 10200,
  problem: null,
  shortage: null,
  problemTag: null,
  position: null,
  skipped: 0,
};
const at = (change: Partial<Job>): JobsOverview => ({
  jobs: [{ ...job, ...change }],
  idle: "trialDone",
  left: 0,
  isAnalyzed: null,
  photos: 15012,
  failed: 9,
  skipped: [],
});
const folders = [{ connected: true }];
const words = (overview: JobsOverview) => jobWords(overview, folders);

test("a running job says how far and how long", () => {
  expect(words(at({}))).toMatchObject({
    title: "태그 분석 중",
    progress: "4,318 / 14,812장",
    left: "약 2시간 50분 남음",
    action: "pause",
  });
  expect(words(at({ secondsLeft: null })).left).toBe("남은 시간은 시험 후 계산");
  expect(words(at({ kind: "save" }))).toMatchObject({ actionLabel: "멈추기" });
  expect(words(at({ kind: "import", total: null, done: 9120 })).progress).toBe("9,120장 찾음");
});

test("new photos do not look like a trial that just ended", () => {
  const overview: JobsOverview = { ...at({}), jobs: [], idle: "photosLeft", left: 10 };
  expect(words(overview)).toMatchObject({ title: "분석할 사진", progress: "10장" });
});

test("grouping faces has no numbers", () => {
  const grouping = at({ kind: "faces", done: 14812, position: { type: "grouping" } });
  expect(words(grouping)).toMatchObject({ title: "비슷한 얼굴을 모으고 있어요", bar: false });
  expect(words(grouping).progress).toBeUndefined();
  expect(announcement(grouping, folders)).toBe("비슷한 얼굴을 모으고 있어요");
});

test("a pause by the user and one by a problem differ", () => {
  expect(words(at({ status: "paused" }))).toMatchObject({
    title: "일시정지됨",
    action: "resume",
  });
  expect(words(at({ status: "paused", problem: "gpuOutOfMemory" }))).toMatchObject({
    title: "멈춤: 그래픽 메모리 부족",
    action: "help",
  });
});

test("screen readers hear every tenth", () => {
  expect(announcement(at({ done: 4318 }), folders)).toBe("태그 분석 중 20%");
  expect(announcement(at({ done: 4319 }), folders)).toBe("태그 분석 중 20%");
});

test("the end names the photos with a result, when that is known", () => {
  const done: JobsOverview = { ...at({}), jobs: [], idle: "allDone" };
  expect(jobWords(done, folders).title).toBe("15,003장 분석 끝남");
  // Photos out of reach have no result, and nobody counted them.
  const gone = [...folders, { connected: false }];
  expect(jobWords(done, gone).title).toBe("사진 분석 끝남");
  expect(jobWords(done, null).title).toBe("사진 분석 끝남");
  expect(jobWords({ ...done, photos: 9 }, folders).title).toBe("사진 분석 끝남");
});

test("a pause with nothing to count tells no numbers", () => {
  for (const status of ["paused", "interrupted"] as const) {
    const empty = at({ kind: "faces", total: 0, done: 0, status });
    expect(words(empty)).toMatchObject({ title: "일시정지됨", action: "resume" });
    expect(words(empty).progress).toBeUndefined();
  }
});
