import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { toast } from "svelte-sonner";
import { change, changedQuietly, offerBack, undoneText, withdrawOutdated } from "./changes";
import { say } from "./toasts.svelte";

afterEach(() => void vi.restoreAllMocks());

test("undo says what it took back", () => {
  expect(undoneText({ kind: "dates", count: 3 })).toBe("사진 3장의 날짜를 되돌렸어요");
  expect(undoneText({ kind: "tagEnabled", count: 1 })).toBe("태그 켜기·끄기를 되돌렸어요");
});

test("a step without words closes the 취소 of the one before, and nothing else", async () => {
  const closed = vi.spyOn(toast, "dismiss");
  await change(commands.setTagEnabled(3, false), () => "껐어요");
  await change(commands.setTagEnabled(3, true), () => "켰어요");
  expect(closed).not.toHaveBeenCalled();
  changedQuietly();
  expect(closed).toHaveBeenCalledOnce();

  await change(commands.setTagEnabled(3, false), () => "껐어요");
  say("다른 말");
  changedQuietly();
  expect(closed).toHaveBeenCalledOnce();
});

test("an offered 취소 goes once groups were made again and it can no longer be done", async () => {
  const closed = vi.spyOn(toast, "dismiss");
  const merge = { id: 7, kind: "merge", count: 2, about: null } as const;
  offerBack(merge, "합쳤어요");
  const newest = vi.spyOn(commands, "getLastChange");
  newest.mockResolvedValue({ status: "ok", data: merge });
  await withdrawOutdated();
  expect(closed).not.toHaveBeenCalled();
  newest.mockResolvedValue({ status: "ok", data: null });
  await withdrawOutdated();
  await withdrawOutdated();
  expect(closed).toHaveBeenCalledOnce();
});
