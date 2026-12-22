import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test, vi } from "vitest";
import { commands, unwrap } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import ApplyScope from "./ApplyScope.svelte";

test("a changed built-in tag and the others start together, whatever changes meanwhile", async () => {
  const [, tag] = await unwrap(commands.listTags());
  if (!tag) throw new Error("no tag");
  const estimate = { status: "ok" as const, data: { photos: 14_812, seconds: 12_000 } };
  vi.spyOn(commands, "estimateApply").mockResolvedValue(estimate);
  const applied = vi.spyOn(commands, "applyTags").mockResolvedValue({ status: "ok", data: null });
  const all = vi.spyOn(commands, "startFullRun").mockResolvedValue({ status: "ok", data: 2 });
  const ondone = vi.fn();
  const props = { open: true, tags: [tag], others: { seconds: 14_000 }, onclose: vi.fn(), ondone };
  const { rerender } = render(ApplyScope, props);

  await fireEvent.click(await screen.findByRole("button", { name: "14,812장에 적용" }));
  // The first job hides the others, and the tag is applied now.
  await rerender({ tags: [], others: null });
  library.changed(false);

  await vi.waitFor(() => expect(ondone).toHaveBeenCalledWith(true));
  expect(applied).toHaveBeenCalledWith([tag.id], { type: "everything" });
  expect(all).toHaveBeenCalledOnce();
});
