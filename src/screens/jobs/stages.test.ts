import { expect, test } from "vitest";
import type { Job, JobsOverview } from "$lib/api";
import { skippedText, stagesOf } from "./stages";

const job = (kind: Job["kind"], change: Partial<Job> = {}): Job => ({
  id: 1,
  kind,
  status: "running",
  done: 25,
  total: 100,
  secondsLeft: null,
  problem: null,
  position: null,
  skipped: 0,
  ...change,
});
const at = (jobs: Job[], idle: JobsOverview["idle"], isAnalyzed: boolean | null = false) => ({
  jobs,
  idle,
  isAnalyzed,
  left: 0,
  photos: 15012,
  failed: 0,
  skipped: [],
});
const looks = (overview: JobsOverview, faces: Parameters<typeof stagesOf>[1] = null) =>
  stagesOf(overview, faces).map(({ is, note }) => `${is} ${note}`);

test("stages say what is done, what runs and what comes", () => {
  expect(
    looks(at([job("tags"), job("faces", { status: "yielding" })], "trialDone"), "running"),
  ).toEqual(["done 15,012장", "done 끝남", "now 25%", "later 이어서 할 차례"]);
  expect(looks(at([job("tags", { status: "paused" })], "trialDone"), "done")[2]).toBe(
    "now 25%에서 멈춤",
  );
  expect(looks(at([], "imported"), "off")).toEqual([
    "done 15,012장",
    "later 아직 안 함",
    "later 아직 안 함",
    "later 꺼 뒀어요",
  ]);
  expect(looks(at([job("save")], "trialDone", true), "done")[2]).toBe("done 끝남");
  expect(looks(at([], "photosLeft"), "done").slice(1, 3)).toEqual([
    "done 끝남",
    "later 남은 사진 있음",
  ]);
});

test("what is left to analyze is told beside other jobs, except while it changes", () => {
  for (const kind of ["faces", "copy", "save"] as const) {
    expect(looks(at([job(kind)], "trialDone", true), "done")[2]).toBe("done 끝남");
    expect(looks(at([job(kind)], "trialDone", false), "done")[2]).toBe("later 남은 사진 있음");
  }
  expect(looks(at([job("import")], "trialDone", null), "done")[2]).toBe("unknown ");
  expect(looks(at([job("import")], "imported"), "done")[2]).toBe("later 아직 안 함");
});

test("skipped files are added up over the folders", () => {
  const skipped = (extension: string, files: number) => ({ extension, files });
  expect(
    skippedText([
      { skipped: [skipped("mov", 200), skipped("mp4", 14), skipped("", 5)] },
      { skipped: [skipped("mov", 98), skipped("pdf", 3), skipped("txt", 2)] },
    ]),
  ).toBe("MOV 298, MP4 14, PDF 3, 그 밖 7");
  expect(skippedText([])).toBe("");
});
