import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type PhotoDetail } from "$lib/api";
import { library } from "$lib/app/library.svelte";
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
  render(People, { detail, shown: detail, asOf: library.made, near: null });
  expect(screen.queryByText("누구인가요?")).toBeNull();
  const no = screen.getByRole("button", { name: "다른 사람이에요" });
  await fireEvent.click(no);
  await fireEvent.click(no);
  expect(answer).toHaveBeenCalledTimes(1);
  expect(answer).toHaveBeenCalledWith({ face: 10, person: 3 }, false);
});

test("without a question it asks who it is", async () => {
  const detail = { ...(await photo()), faceQuestion: null };
  render(People, { detail, shown: detail, asOf: library.made, near: null });
  expect(screen.getByText("누구인가요?")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "맞아요" })).toBeNull();
});

test.each([
  ["다른 사람이에요", "누구인가요?"],
  ["맞아요", "민준 더 보기"],
])("after “%s” the focus goes on in the same place", async (choice, next) => {
  const detail = await photo();
  vi.spyOn(commands, "answerFaceQuestion").mockResolvedValue({
    status: "ok",
    data: { id: 1, kind: "pairAnswer", count: 1, about: null },
  });
  const { rerender } = render(People, { detail, shown: detail, asOf: library.made, near: null });
  const button = screen.getByRole("button", { name: choice });
  button.focus();
  await fireEvent.click(button);
  await new Promise((done) => setTimeout(done, 50));
  const faces = detail.faces.map((face) => ({ ...face, person: choice === "맞아요" ? 3 : null }));
  const after = { ...detail, faces, faceQuestion: null };
  await rerender({ detail: after, shown: after, asOf: library.made });
  await vi.waitFor(() => {
    expect(document.activeElement).toBe(screen.getByRole("button", { name: next }));
  });
});

test("reading the photo again while an answer is on its way opens no second answer", async () => {
  const detail = await photo();
  const answer = vi.spyOn(commands, "answerFaceQuestion").mockReturnValue(new Promise(() => {}));
  const { rerender } = render(People, { detail, shown: detail, asOf: library.made, near: null });
  await fireEvent.click(screen.getByRole("button", { name: "맞아요" }));
  const again = { ...detail, faceQuestion: { face: 10, person: 3 } };
  await rerender({ detail: again, shown: again, asOf: library.made });
  const no = screen.getByRole<HTMLButtonElement>("button", { name: "다른 사람이에요" });
  expect(no.disabled).toBe(true);
  await fireEvent.click(no);
  expect(answer).toHaveBeenCalledTimes(1);
});
