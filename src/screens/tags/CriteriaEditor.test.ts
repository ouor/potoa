import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, unwrap } from "$lib/api";
import { hold } from "$lib/testing/hold";
import CriteriaEditor from "./CriteriaEditor.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("the tag that was changed is tried, not the one chosen meanwhile", async () => {
  const [first, second] = (await unwrap(commands.listTags())).filter((tag) => !tag.alwaysOn);
  if (!first || !second) throw new Error("no tags");
  const ontrial = vi.fn();
  const { rerender } = render(CriteriaEditor, { tag: first, ontrial });
  const [question] = screen.getAllByRole("textbox");
  if (!question) throw new Error("no question");
  await fireEvent.input(question, { target: { value: "다른 질문인가?" } });
  const started = vi.spyOn(commands, "startTrial").mockResolvedValue({ status: "ok", data: 1 });
  const updates = hold("updateTag");
  await fireEvent.click(screen.getByRole("button", { name: /장 시험$/ }));
  await updates.waits();
  await rerender({ tag: second });
  updates.letGo(true);
  await vi.waitFor(() => expect(ontrial).toHaveBeenCalledWith(first.id));
  expect(started).toHaveBeenCalledExactlyOnceWith(first.id);
});
