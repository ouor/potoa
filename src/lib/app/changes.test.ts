import { expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { toast } from "svelte-sonner";
import { change, changedQuietly, undoneText } from "./changes";
import { say } from "./toasts.svelte";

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
