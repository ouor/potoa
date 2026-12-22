import { expect, test, vi } from "vitest";
import { commands, type TagQuestion } from "$lib/api";
import { maker } from "./maker.svelte";

test("an answer stays with its question while one goes back", async () => {
  const questions: TagQuestion[] = [1, 2, 3].map((photo) => ({ photo, guess: 1 }));
  maker.id = 1;
  maker.step = "questions";
  maker.questions = questions;
  maker.answers = ["unknown"];
  maker.at = 1;
  const change = { kind: "tag", count: 1 } as never;
  let finish: () => void = () => undefined;
  const answered = vi.spyOn(commands, "answerTagQuestion").mockImplementation(async () => {
    await new Promise<void>((done) => (finish = done));
    return { status: "ok", data: change };
  });

  const answer = maker.answer("right");
  await vi.waitFor(() => expect(answered).toHaveBeenCalledOnce());
  maker.back();
  void maker.answer("wrong");
  finish();
  await answer;

  expect(answered).toHaveBeenCalledOnce();
  expect(maker.answers).toEqual(["unknown", "right"]);
  expect(maker.at).toBe(2);
});
