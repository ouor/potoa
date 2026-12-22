import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type PhotoDetail } from "$lib/api";
import People from "./People.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

async function photo(): Promise<PhotoDetail> {
  const answer = await commands.getPhoto(1);
  if (answer.status === "error") throw new Error("no photo");
  const area = { left: 0, top: 0, width: 0.1, height: 0.1 };
  return {
    ...answer.data,
    faces: [{ id: 10, cluster: 500, person: null, area }],
    people: [{ id: 3, name: "민준", confirmed: true }],
    unsurePeople: [],
    peopleWithoutFace: [3],
    faceQuestion: { face: 10, person: 3 },
  };
}

test("one name and one face: asks whether they belong together, and takes one answer", async () => {
  const detail = await photo();
  const answer = vi.spyOn(commands, "answerFaceQuestion").mockResolvedValue({
    status: "ok",
    data: { id: 1, kind: "pairAnswer", count: 1, about: null },
  });
  render(People, { detail, shown: detail, near: null });
  expect(screen.queryByText("누구인가요?")).toBeNull();
  const no = screen.getByRole("button", { name: "다른 사람이에요" });
  await fireEvent.click(no);
  await fireEvent.click(no);
  expect(answer).toHaveBeenCalledTimes(1);
  expect(answer).toHaveBeenCalledWith({ face: 10, person: 3 }, false);
});

test("without a question it asks who it is", async () => {
  const detail = { ...(await photo()), faceQuestion: null };
  render(People, { detail, shown: detail, near: null });
  expect(screen.getByText("누구인가요?")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "맞아요" })).toBeNull();
});
