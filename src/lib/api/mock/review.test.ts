/** As strict as Rust, or the screens would hide answers that are given twice. */
import { expect, test } from "vitest";
import { commands, unwrap, type ReviewSubmission, type SeenGroup } from "$lib/api";

test("a page submitted twice changes nothing the second time", async () => {
  const [group] = await unwrap(commands.listReviewGroups());
  if (!group) throw new Error("no questions");
  const { list, tag, value } = group;
  const page = await unwrap(commands.getReviewPage(list, tag, value, 6));
  const submission: ReviewSubmission = { list, tag, value, shown: page.photos, wrong: [] };

  const first = await unwrap(commands.submitReview(submission));
  expect(first.remaining).toBe(page.remaining - 6);
  const second = await unwrap(commands.submitReview(submission));
  expect(second.remaining).toBe(first.remaining);

  // The first one is still the last change.
  expect(await unwrap(commands.undoReview())).toEqual(submission);
  const again = await unwrap(commands.getReviewPage(list, tag, value, 6));
  expect(again).toEqual(page);
  expect(await commands.undoReview()).toMatchObject({ error: { code: "stale" } });
});

test("a question about two groups is answered once", async () => {
  const question = await unwrap(commands.nextPairQuestion());
  if (!question) throw new Error("no question");
  const sides = question.sides.map(({ cluster, faces }) => ({
    group: { type: "cluster", id: cluster },
    faces,
  })) as [SeenGroup, SeenGroup];
  await unwrap(commands.answerPairQuestion(sides, "different"));
  expect(await commands.answerPairQuestion(sides, "same")).toMatchObject({
    error: { code: "stale" },
  });
});
