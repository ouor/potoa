import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { hold } from "$lib/testing/hold";
import PairQuestion from "./PairQuestion.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("a second key waits for the next question", async () => {
  const answer = vi.spyOn(commands, "answerPairQuestion");
  const press = (key: string) => fireEvent.keyDown(document.body, { key, code: `Digit${key}` });
  render(PairQuestion, { questions: 5 });
  await screen.findByText("같은 사람인가요?");
  const questions = hold("nextPairQuestion");
  await press("2");
  await questions.waits();
  await press("1");
  expect(answer).toHaveBeenCalledTimes(1);
  questions.letGo(true);
  await vi.waitFor(async () => {
    await press("3");
    expect(answer).toHaveBeenCalledTimes(2);
  });
  expect(answer.mock.calls[1]?.[0]).not.toEqual(answer.mock.calls[0]?.[0]);
});

test("groups that are made again do not change the question on screen", async () => {
  const next = vi.spyOn(commands, "nextPairQuestion");
  // What the test before has done is counted by then.
  await new Promise((done) => setTimeout(done, 100));
  render(PairQuestion, { questions: 5 });
  await screen.findByText("같은 사람인가요?");
  library.changed(false);
  await new Promise((done) => setTimeout(done, 200));
  expect(next).toHaveBeenCalledTimes(1);
  library.changed(true);
  await vi.waitFor(() => expect(next).toHaveBeenCalledTimes(2));
});
