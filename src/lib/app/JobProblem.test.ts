import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test } from "vitest";
import type { Job } from "$lib/api";
import JobProblem from "./JobProblem.svelte";
import { navigation } from "./navigation.svelte";

test("a question that is too long leads to its tag", async () => {
  const job: Job = {
    id: 1,
    kind: "tags",
    status: "paused",
    done: 0,
    total: 10,
    secondsLeft: null,
    problem: "questionTooLong",
    shortage: null,
    problemTag: 7,
    position: null,
    skipped: 0,
  };
  render(JobProblem, { job, problem: "questionTooLong" });
  await fireEvent.click(screen.getByRole("button", { name: "태그 고치기" }));
  expect([navigation.screen, navigation.tag]).toEqual(["tags", 7]);
});
