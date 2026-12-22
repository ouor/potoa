import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type CopyRun } from "$lib/api";
import { copies } from "$lib/app/copies.svelte";
import { emptyQuery } from "$lib/app/query";
import { hold } from "$lib/testing/hold";
import StatusBar from "../StatusBar.svelte";
import CopyDialog from "./Dialog.svelte";
import Result from "./Result.svelte";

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
  await screen.findByText("보낼 사진");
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

/** The next previews count these photos, as after an analysis found more. */
async function countAs(photos: number, unsure = 0) {
  const real = commands.previewCopy;
  vi.spyOn(commands, "previewCopy").mockImplementation(async (...asked) => {
    const answer = await real(...asked);
    return answer.status === "ok"
      ? { ...answer, data: { ...answer.data, photos, unsure } }
      : answer;
  });
}

test.each([
  ["photos", 5, 0],
  ["unsure photos", 2, 1],
])("a copy never starts with a number of %s nobody saw", async (_, photos, unsure) => {
  const button = await open();
  const start = vi.spyOn(commands, "startCopy");
  await countAs(photos, unsure);
  await fireEvent.input(screen.getByLabelText("새 폴더 이름"), { target: { value: "여행" } });
  await fireEvent.click(button);
  await screen.findByText("그사이 바뀐 것이 있어 다시 셌어요");
  expect(start).not.toHaveBeenCalled();
  await fireEvent.click(screen.getByRole("button", { name: `${photos}장 복사하기` }));
  await vi.waitFor(() => expect(start).toHaveBeenCalledTimes(1));
});

test("a late list of copies does not replace a newer one", async () => {
  const run = (isOpen: boolean): CopyRun => ({
    id: 77,
    job: 7,
    isOpen,
    startedAt: 0,
    folder: "D:\\보낼 사진",
    photos: 1,
    copied: isOpen ? 0 : 1,
    undated: 0,
    uploads: null,
    failed: [],
    retryable: 0,
  });
  const late: ((isOpen: boolean) => void)[] = [];
  vi.spyOn(commands, "listCopyRuns").mockImplementation(
    () =>
      new Promise((answer) => {
        late.push((isOpen) => answer({ status: "ok", data: [run(isOpen)] }));
      }),
  );
  const asked = [copies.load(), copies.load()];
  late[1]?.(false);
  late[0]?.(true);
  await Promise.all(asked);
  expect(copies.runs.map(({ isOpen }) => isOpen)).toEqual([false]);
});

test("nothing says that photos stay here while the copies go where they are uploaded", async () => {
  const real = commands.previewCopy;
  vi.spyOn(commands, "previewCopy").mockImplementation(async (...asked) => {
    const answer = await real(...asked);
    const uploads = asked[1] === null ? { service: "OneDrive" } : null;
    return answer.status === "ok" ? { ...answer, data: { ...answer.data, uploads } } : answer;
  });
  const list = commands.listCopyRuns;
  const earlier = await list();
  const older = new Set(earlier.status === "ok" ? earlier.data.map(({ id }) => id) : []);
  vi.spyOn(commands, "listCopyRuns").mockImplementation(async () => {
    const answer = await list();
    const uploads = { service: "OneDrive" };
    return answer.status === "ok"
      ? {
          ...answer,
          data: answer.data.map((run) => (older.has(run.id) ? run : { ...run, uploads })),
        }
      : answer;
  });
  render(StatusBar);
  const promise = () => screen.queryByText("사진은 이 PC 밖으로 나가지 않아요");
  expect(promise()).toBeTruthy();
  const button = await open();
  expect(promise()).toBeNull();
  await fireEvent.click(screen.getByRole("button", { name: "다른 곳 고르기" }));
  await vi.waitFor(() => expect(promise()).toBeTruthy());

  copies.shown = null;
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  copies.shown = { target: { query: emptyQuery, photos: [1, 2] } };
  await vi.waitFor(() => expect(promise()).toBeNull());
  void button;
  await fireEvent.click(await screen.findByRole("button", { name: "2장 복사하기" }));
  await screen.findByRole("heading", { name: "폴더로 복사하는 중" });
  expect(promise()).toBeNull();
  copies.shown = null;
  expect(copies.runs[0]?.isOpen).toBe(true);
  expect(promise()).toBeNull();
  copies.runs = copies.runs.map((run) => ({ ...run, isOpen: false }));
  await vi.waitFor(() => expect(promise()).toBeTruthy());
});

test("the result says how to send the photos, once there are some", async () => {
  await fireEvent.click(await open());
  await vi.waitFor(() => expect(copies.run).toBeTruthy());
  const { run } = copies;
  if (!run) throw new Error("no run");
  cleanup();
  const how = "폴더를 열어 사진을 메신저 창으로 끌어 놓으면 보낼 수 있어요";
  const { rerender } = render(Result, { run: { ...run, copied: 2 } });
  expect(screen.getByText(how)).toBeTruthy();
  await rerender({ run: { ...run, copied: 0 } });
  expect(screen.queryByText(how)).toBeNull();
});
