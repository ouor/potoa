import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type AppError } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import Folders from "./Folders.svelte";

afterEach(() => vi.restoreAllMocks());

test("folders that could not be read are not shown as none, and can be read again", async () => {
  const error = { code: "internal" } as AppError;
  vi.spyOn(commands, "listFolders").mockResolvedValueOnce({ status: "error", error });
  await library.retry();
  render(Folders);
  expect(screen.getByText("사진 폴더를 불러오지 못했어요")).toBeTruthy();

  await fireEvent.click(screen.getByRole("button", { name: "다시 시도" }));
  await waitFor(() => expect(screen.queryByText("사진 폴더를 불러오지 못했어요")).toBeNull());
  expect(library.folders?.length).toBeGreaterThan(0);
});
