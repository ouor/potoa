import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { copies } from "$lib/app/copies.svelte";
import { emptyQuery } from "$lib/app/query";
import { hold } from "$lib/testing/hold";
import CopyDialog from "./Dialog.svelte";

afterEach(() => {
  copies.shown = null;
  cleanup();
  vi.restoreAllMocks();
});

async function open() {
  render(CopyDialog);
  copies.shown = { target: { query: emptyQuery, photos: [1, 2] } };
  return screen.findByRole<HTMLButtonElement>("button", { name: "2장 복사하기" });
}

test("a folder that takes no files is explained in place, and another one can be chosen", async () => {
  const start = await open();
  const refuse = vi.spyOn(commands, "startCopy").mockResolvedValueOnce({
    status: "error",
    error: { code: "folderReadOnly", detail: "", field: null, shortage: null },
  });
  await fireEvent.click(start);
  await screen.findByText("이 폴더에는 파일을 만들 수 없어요");
  await fireEvent.click(screen.getByRole("button", { name: "다른 곳 고르기" }));
  await screen.findByText("E:\\보낼 사진");
  expect(screen.queryByText("이 폴더에는 파일을 만들 수 없어요")).toBeNull();
  await fireEvent.click(start);
  await screen.findByRole("heading", { name: "폴더로 복사하는 중" });
  expect(refuse).toHaveBeenCalledTimes(2);
});

test("a folder that is uploaded says so and still takes the copies", async () => {
  const real = commands.previewCopy;
  vi.spyOn(commands, "previewCopy").mockImplementation(async (...asked) => {
    const answer = await real(...asked);
    const uploads = asked[1] === null ? { service: "OneDrive" } : null;
    return answer.status === "ok" ? { ...answer, data: { ...answer.data, uploads } } : answer;
  });
  const start = await open();
  screen.getByText("이 폴더는 OneDrive에 있어요");
  expect(start.disabled).toBe(false);
  await fireEvent.click(screen.getByRole("button", { name: "다른 곳 고르기" }));
  await vi.waitFor(() => {
    expect(screen.queryByText("이 폴더는 OneDrive에 있어요")).toBeNull();
  });
});

test("Enter right after typing copies under the name just typed", async () => {
  const start = await open();
  const previews = vi.spyOn(commands, "previewCopy");
  await fireEvent.input(screen.getByLabelText("새 폴더 이름"), { target: { value: "여행" } });
  await fireEvent.click(start);
  await screen.findByRole("heading", { name: "폴더로 복사하는 중" });
  expect(previews.mock.calls.map(([, , name]) => name)).toEqual(["여행"]);
  expect(copies.run?.folder).toMatch(/여행$/);
});

test("a dialog closed while the copy starts stays closed", async () => {
  const start = await open();
  const starting = hold("startCopy");
  await fireEvent.click(start);
  await starting.waits();
  copies.shown = null;
  const listed = vi.spyOn(commands, "listCopyRuns");
  starting.letGo(true);
  await vi.waitFor(() => {
    expect(listed).toHaveBeenCalled();
  });
  await listed.mock.results[0]?.value;
  expect(copies.shown).toBeNull();
});
