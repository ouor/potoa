import { cleanup, render, screen } from "@testing-library/svelte";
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
