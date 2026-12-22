import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type Job, type JobStatus } from "$lib/api";
import { library } from "./library.svelte";
import StatusBar from "./StatusBar.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const grouping: Job = {
  id: 5,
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

/** What an event of the app does. */
function show(status: JobStatus) {
  if (!library.jobs) throw new Error("no jobs");
  library.jobs = { ...library.jobs, jobs: [{ ...grouping, status }] };
}

test.each<[string, JobStatus, JobStatus]>([
  ["일시정지", "running", "paused"],
  ["이어서 하기", "paused", "running"],
])("%s does one thing, also when the event comes before the answer", async (name, now, then) => {
  await library.loadJobs();
  const sent: string[] = [];
  const answer = (command: string) => async () => {
    sent.push(command);
    show(then);
    await tick();
    return { status: "ok" as const, data: null };
  };
  vi.spyOn(commands, "pauseJob").mockImplementation(answer("pause"));
  vi.spyOn(commands, "resumeJob").mockImplementation(answer("resume"));
  show(now);
  render(StatusBar);
  await fireEvent.click(screen.getByRole("button", { name }));
  await new Promise((done) => setTimeout(done, 50));
  expect(sent).toEqual([now === "running" ? "pause" : "resume"]);
});
