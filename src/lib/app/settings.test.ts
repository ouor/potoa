import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { commands, unwrap, type Settings } from "$lib/api";
import { settings } from "./settings.svelte";

let sent: Settings[] = [];
let answers: ((ok: boolean) => void)[] = [];

beforeEach(async () => {
  await settings.load();
  await settings.change({ theme: "light", dismissed: [] });
  sent = [];
  answers = [];
  vi.spyOn(commands, "updateSettings").mockImplementation(async (wanted) => {
    sent.push(wanted);
    const ok = await new Promise<boolean>((go) => answers.push(go));
    return ok
      ? { status: "ok", data: null }
      : { status: "error", error: { code: "internal", detail: "" } as never };
  });
});
afterEach(() => vi.restoreAllMocks());

const next = async (ok: boolean) => {
  await vi.waitFor(() => expect(answers.length).toBeGreaterThan(0));
  answers.shift()?.(ok);
};

test("a change that could not be saved does not take the one after it along", async () => {
  const first = settings.change({ theme: "dark" });
  const second = settings.change({ dismissed: ["a"] });
  await next(false);
  await first;
  expect(settings.current).toMatchObject({ theme: "light", dismissed: ["a"] });
  await next(true);
  await second;
  expect(sent.at(-1)).toMatchObject({ theme: "light", dismissed: ["a"] });
  expect(settings.current).toMatchObject({ theme: "light", dismissed: ["a"] });
});

test("settings that cannot be read are told, and read at the next try", async () => {
  vi.spyOn(commands, "getSettings").mockResolvedValueOnce({
    status: "error",
    error: { code: "internal", detail: "" } as never,
  });
  await settings.load();
  expect(settings.error).not.toBeNull();
  await settings.load();
  expect(settings.error).toBeNull();
  expect(settings.current).toEqual(await unwrap(commands.getSettings()));
});
