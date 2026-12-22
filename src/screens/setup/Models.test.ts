import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, unwrap, type ModelState } from "$lib/api";
import Models from "./Models.svelte";

afterEach(cleanup);

/** Everything is here except the optional draft model. */
async function withDraftModel(state: ModelState) {
  const all = await unwrap(commands.listModels());
  const data = all.map((model) => ({
    ...model,
    state: model.info.id === "draftModel" ? state : { type: "ready" as const },
  }));
  vi.spyOn(commands, "listModels").mockResolvedValue({ status: "ok", data });
  render(Models);
}

test.each<[string, ModelState, string]>([
  ["still arrives", { type: "downloading", received: 1000 }, "받기 취소"],
  ["failed", { type: "stopped", received: 1000, problem: "downloadFailed" }, "이어받기"],
])("the next step stays open while the optional model %s", async (_, state, other) => {
  await withDraftModel(state);
  expect(await screen.findByRole("button", { name: other })).toBeTruthy();
  expect(screen.getByRole("button", { name: /^(다음|태그 화면으로)$/ })).toBeTruthy();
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
    expect.stringMatching(/^새 태그 초안 쓰기 [\d.]+GB$/),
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
