import { afterEach, expect, test, vi } from "vitest";
import type { UnfinishedTag } from "$lib/api";
import { emptyDefinition } from "./definition";

const definition = { ...emptyDefinition(), name: "자전거 타기" };

/** As after a new start of the app. */
async function freshMaker(kept: UnfinishedTag | null) {
  vi.resetModules();
  const api = await import("$lib/api");
  vi.spyOn(api.commands, "getUnfinishedTag").mockResolvedValue({ status: "ok", data: kept });
  const keep = vi
    .spyOn(api.commands, "keepUnfinishedTag")
    .mockResolvedValue({ status: "ok", data: null });
  const { maker } = await import("./maker.svelte");
  return { maker, keep };
}

afterEach(() => void vi.useRealTimers());

test("a draft comes back after the app was closed", async () => {
  const { maker } = await freshMaker({ request: "자전거", definition });
  await maker.restore();
  expect(maker.unsaved).toBe(true);
  expect(maker.definition.name).toBe("자전거 타기");
  expect(maker.request).toBe("자전거");
});

test("a kept draft does not replace what is being written", async () => {
  const { maker } = await freshMaker({ request: "자전거", definition });
  maker.write({ ...definition, name: "눈 오는 날" });
  await maker.restore();
  expect(maker.definition.name).toBe("눈 오는 날");
});

test("writing keeps the draft, throwing it away forgets it, and undo brings it back", async () => {
  const { maker, keep } = await freshMaker(null);
  vi.useFakeTimers();
  maker.write(definition);
  maker.change({ ...definition, name: "자전거" });
  vi.runAllTimers();
  expect(keep).toHaveBeenCalledOnce();
  expect(keep.mock.lastCall?.[0]?.definition?.name).toBe("자전거");

  maker.change(definition);
  const bringBack = maker.discard();
  vi.runAllTimers();
  expect(keep.mock.lastCall?.[0]).toBeNull();
  expect(maker.unsaved).toBe(false);

  bringBack();
  vi.runAllTimers();
  expect(maker.unsaved).toBe(true);
  expect(keep.mock.lastCall?.[0]?.definition?.name).toBe("자전거 타기");
});

test("a stored tag is not kept a second time", async () => {
  const { maker, keep } = await freshMaker(null);
  const { TAGS } = await import("$lib/api/mock/library");
  const [tag] = TAGS;
  if (!tag) throw new Error("no tag");
  vi.useFakeTimers();
  maker.resume(tag);
  maker.change(definition);
  vi.runAllTimers();
  expect(keep).not.toHaveBeenCalled();
});

test("without the AI that drafts, the words stay and it is offered", async () => {
  const { maker } = await freshMaker(null);
  const { commands } = await import("$lib/api");
  const error = { code: "modelMissing" as const, detail: "", field: null, shortage: null };
  vi.spyOn(commands, "draftTag").mockResolvedValue({ status: "error", error });
  maker.request = "자전거 타는 사진";
  await maker.draft();
  expect(maker).toMatchObject({ step: "request", lacksModel: true, request: "자전거 타는 사진" });
});
