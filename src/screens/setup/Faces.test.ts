import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { findFaces } from "$lib/app/faces";
import { settings } from "$lib/app/settings.svelte";
import Faces from "./Faces.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

/** As Rust keeps it: only its own command changes the answer. */
let saved: boolean | null;
function answerWith(facesEnabled: boolean | null) {
  saved = facesEnabled;
  const real = commands.getSettings;
  vi.spyOn(commands, "getSettings").mockImplementation(async () => {
    const answer = await real();
    return answer.status === "error"
      ? answer
      : { ...answer, data: { ...answer.data, facesEnabled: saved } };
  });
  const allow = vi.spyOn(commands, "setFacesEnabled").mockImplementation((enabled) => {
    saved = enabled;
    return Promise.resolve({ status: "ok", data: null });
  });
  const start = vi.spyOn(commands, "startFaces").mockResolvedValue({ status: "ok", data: 1 });
  return { allow, start };
}
let calls: ReturnType<typeof answerWith>;
beforeEach(async () => {
  calls = answerWith(null);
  await settings.load();
});

test("nothing looks for faces before the answer", async () => {
  render(Faces);
  const find = await screen.findByRole("button", { name: "얼굴 찾기" });
  expect(calls.start).not.toHaveBeenCalled();
  expect(calls.allow).not.toHaveBeenCalled();
  await fireEvent.click(find);
  const answer = await screen.findByText("얼굴도 찾을게요.");
  expect(document.activeElement?.contains(answer)).toBe(true);
  expect(document.activeElement).not.toBe(document.body);
  await vi.waitFor(() => expect(calls.start).toHaveBeenCalledTimes(1));
  expect(settings.current?.facesEnabled).toBe(true);
});

test("a no is kept, asked once, and can be turned round later", async () => {
  render(Faces);
  await fireEvent.click(await screen.findByRole("button", { name: "안 찾기" }));
  await screen.findByText("얼굴은 찾지 않을게요.");
  expect(saved).toBe(false);
  expect(calls.start).not.toHaveBeenCalled();
  cleanup();
  render(Faces);
  expect(screen.queryByText("사람도 찾을까요?")).toBeNull();

  expect(await findFaces()).toBe(true);
  expect(saved).toBe(true);
  expect(calls.allow.mock.invocationCallOrder.at(-1)).toBeLessThan(
    calls.start.mock.invocationCallOrder[0] ?? 0,
  );
});
