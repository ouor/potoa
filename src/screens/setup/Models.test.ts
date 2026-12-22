import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, unwrap, type ModelState } from "$lib/api";
import { setup } from "$lib/app/setup.svelte";
import Models from "./Models.svelte";

afterEach(() => {
  cleanup();
  setup.forDrafts = false;
});

/** The states of the needed files and of the one that drafts tags. */
async function show(needed: ModelState, drafts: ModelState, forDrafts = false) {
  vi.restoreAllMocks();
  const all = await unwrap(commands.listModels());
  const data = all.map((model) => ({
    ...model,
    state: model.info.id === "draftModel" ? drafts : needed,
  }));
  vi.spyOn(commands, "listModels").mockResolvedValue({ status: "ok", data });
  setup.forDrafts = forDrafts;
  render(Models);
  await screen.findAllByRole("listitem");
  return all;
}
const missing: ModelState = { type: "missing" };

test("the first run gets only what the app needs, with one button", async () => {
  const all = await show(missing, missing);
  expect(screen.queryByText(/초안/)).toBeNull();
  const get = screen.getByRole<HTMLButtonElement>("button", { name: "1.3GB 받기" });
  expect(get.disabled).toBe(true);
  expect(screen.getByText("라이선스에 동의하면 받을 수 있어요").closest(".buttons")).toBe(
    get.closest(".buttons"),
  );
  await fireEvent.click(screen.getByRole("checkbox"));
  const download = vi.spyOn(commands, "downloadModels").mockResolvedValue({
    status: "ok",
    data: null,
  });
  await fireEvent.click(get);
  const ids = all.map(({ info }) => info.id).filter((id) => id !== "draftModel");
  expect(download).toHaveBeenCalledExactlyOnceWith(ids);
});

test.each<ModelState>([
  missing,
  { type: "downloading", received: 1000 },
  { type: "stopped", received: 1000, problem: "downloadFailed" },
])("the next step does not wait for the AI that drafts tags", async (drafts) => {
  await show({ type: "ready" }, drafts);
  expect(screen.getByRole("button", { name: /^(다음|태그 화면으로)$/ })).toBeTruthy();
  expect(screen.queryByRole("button", { name: /받기/ })).toBeNull();
});

test("the AI that drafts tags has the screen for itself when it is wanted", async () => {
  await show({ type: "ready" }, missing, true);
  expect(screen.getByRole("heading", { name: "새 태그의 초안을 쓰는 AI 받기" })).toBeTruthy();
  expect(screen.getAllByRole("listitem")).toHaveLength(1);
  await fireEvent.click(screen.getByRole("checkbox"));
  const download = vi.spyOn(commands, "downloadModels").mockResolvedValue({
    status: "ok",
    data: null,
  });
  await fireEvent.click(screen.getByRole("button", { name: /^[\d.]+GB 받기$/ }));
  expect(download).toHaveBeenCalledExactlyOnceWith(["draftModel"]);
});

test("says what each part does and how large it is, and keeps the rest and the license near", async () => {
  vi.restoreAllMocks();
  const all = await unwrap(commands.listModels());
  const data = all.map((model) => ({ ...model, state: { type: "missing" as const } }));
  vi.spyOn(commands, "listModels").mockResolvedValue({ status: "ok", data });
  render(Models);
  const items = await screen.findAllByRole("listitem");
  expect(items.map((item) => item.textContent.replace(/\s+/g, " ").trim())).toEqual([
    expect.stringMatching(/^사진 태그 달기 [\d.]+GB$/),
    expect.stringMatching(/^얼굴 찾기 [\d.]+GB$/),
  ]);
  const details = document.querySelector("details");
  expect(details?.open).toBe(false);
  expect(details?.textContent).toContain(data[0]?.info.name);
  expect(screen.getByRole<HTMLButtonElement>("button", { name: /받기$/ }).disabled).toBe(true);
  await fireEvent.click(screen.getByRole("button", { name: "라이선스 보기" }));
  await vi.waitFor(() => expect(details?.open).toBe(true));
  await fireEvent.click(document.activeElement as HTMLElement);
  await screen.findByRole("dialog", { name: data[0]?.info.license ?? "" });
});
