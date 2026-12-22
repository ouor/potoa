import { cleanup, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import { onAppEvent, type Job, type JobsOverview } from "$lib/api";
import { library } from "./library.svelte";
import StartQuestions from "./StartQuestions.svelte";

vi.mock("$lib/api", { spy: true });

afterEach(cleanup);

/** The window was asked to close. */
const close = () => vi.mocked(onAppEvent).mock.lastCall?.[0]({ type: "closeRequested" });

const faces: Job = {
  id: 1,
  kind: "faces",
  status: "running",
  done: 0,
  total: 0,
  secondsLeft: null,
  problem: null,
  shortage: null,
  problemTag: null,
  position: { type: "grouping" },
  skipped: 0,
};

async function show(...jobs: Job[]) {
  await library.loadJobs();
  const overview = library.jobs;
  if (!overview) throw new Error("no jobs");
  const now: JobsOverview = { ...overview, jobs };
  library.jobs = now;
  await tick();
}
const words = () => screen.getByRole("dialog").textContent.replace(/\s+/g, " ");

test("closing while faces are grouped tells no numbers", async () => {
  render(StartQuestions);
  await show(faces);
  close();
  await screen.findByRole("dialog");
  expect(words()).toContain("비슷한 얼굴을 모으고 있어요. 종료해도");
  expect(words()).not.toContain("0 / 0");
});

test("work that ends while the app asks is not called unfinished", async () => {
  render(StartQuestions);
  await show({ ...faces, kind: "tags", done: 3, total: 9, position: { type: "undated" } });
  close();
  await screen.findByRole("dialog");
  expect(words()).toContain("아직 분석하고 있어요");
  expect(words()).toContain("3 / 9장까지 끝났어요. 종료해도");
  await show();
  expect(screen.getByRole("heading", { name: "하던 일이 끝났어요" })).toBeTruthy();
  expect(words()).toContain("이제 종료해도 돼요");
  expect(words()).not.toContain("이어서 할 수 있어요");
  expect(screen.getByRole("button", { name: "종료" })).toBeTruthy();
});

test("work without a number of photos is asked about without one", async () => {
  render(StartQuestions);
  await show({ ...faces, status: "interrupted" });
  await screen.findByRole("dialog");
  expect(words()).toContain("이어서 얼굴을 찾을까요?");
  expect(words()).not.toContain("0 / 0");
});
