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
  position: null,
  skipped: 0,
};
const at = (change: Partial<Job>): JobsOverview => ({
  jobs: [{ ...job, ...change }],
  idle: "trialDone",
  photos: 15012,
  skipped: [],
});

test("a running job says how far and how long", () => {
  expect(jobWords(at({}))).toMatchObject({
    title: "태그 분석 중",
    progress: "4,318 / 14,812장",
    left: "약 2시간 50분 남음",
    action: "pause",
  });
  expect(jobWords(at({ secondsLeft: null })).left).toBe("남은 시간은 시험 후 계산");
  expect(jobWords(at({ kind: "save" }))).toMatchObject({ actionLabel: "멈추기" });
  expect(jobWords(at({ kind: "import", total: null, done: 9120 })).progress).toBe("9,120장 찾음");
});

test("a pause by the user and one by a problem differ", () => {
  expect(jobWords(at({ status: "paused" }))).toMatchObject({
    title: "일시정지됨",
    action: "resume",
  });
  expect(jobWords(at({ status: "paused", problem: "gpuOutOfMemory" }))).toMatchObject({
    title: "멈춤: 그래픽 메모리 부족",
    action: "help",
  });
});

test("screen readers hear every tenth", () => {
  expect(announcement(at({ done: 4318 }))).toBe("태그 분석 중 20%");
  expect(announcement(at({ done: 4319 }))).toBe("태그 분석 중 20%");
});
