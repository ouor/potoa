import { cleanup, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import type { TagScope } from "$lib/api";
import { library } from "./library.svelte";
import { trial } from "./trial.svelte";
import TrialProgress from "./TrialProgress.svelte";

afterEach(cleanup);

const LEFT_OUT = /스크린샷과 문서는 빼고 시험해요/;

async function show(scope: TagScope, total: number) {
  library.changed(true);
  await library.loadJobs();
  await trial.load();
  await vi.waitFor(() => expect(library.tags.length).toBeGreaterThan(0));
  const [first] = library.tags;
  const overview = library.jobs;
  if (!first || !overview || !trial.overview) throw new Error("no library");
  trial.overview = { ...trial.overview, photos: 200 };
  library.tags = [{ ...first, id: 70, builtin: null, scope }];
  library.jobs = {
    ...overview,
    jobs: [
      {
        id: 9,
        kind: "trial",
        status: "running",
        done: 5,
        total,
        secondsLeft: null,
        problem: null,
        shortage: null,
        problemTag: null,
        position: null,
        skipped: 0,
      },
    ],
  };
  render(TrialProgress, { tag: 70 });
  await tick();
}

test("a trial of fewer photos than promised says what it leaves out", async () => {
  await show("ordinaryPhotos", 192);
  expect(screen.getByText("5 / 192장")).toBeTruthy();
  expect(screen.getByText(LEFT_OUT)).toBeTruthy();
});

test.each<[TagScope, number]>([
  ["ordinaryPhotos", 200],
  ["everything", 192],
])("nothing is said to be left out of %s with %i photos", async (scope, total) => {
  await show(scope, total);
  expect(screen.queryByText(LEFT_OUT)).toBeNull();
});
