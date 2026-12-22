import { afterEach, expect, test, vi } from "vitest";
import type { TagQuestion } from "$lib/api";
import { hold } from "$lib/testing/hold";
import { maker } from "./maker.svelte";

afterEach(() => vi.restoreAllMocks());

test("an answer stays with its question while one goes back", async () => {
  const questions: TagQuestion[] = [1, 2, 3].map((photo) => ({ photo, guess: 1 }));
  maker.id = 1;
  maker.step = "questions";
  maker.questions = questions;
  maker.answers = ["unknown"];
  maker.at = 1;
  const given = hold("answerTagQuestion");

  const answer = maker.answer("right");
  await given.waits();
  maker.back();
  void maker.answer("wrong");
  given.letGo(true);
  await answer;

  expect(given.calls).toHaveLength(1);
  expect(maker.answers).toEqual(["unknown", "right"]);
  expect(maker.at).toBe(2);
});
