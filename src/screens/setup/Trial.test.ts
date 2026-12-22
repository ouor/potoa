import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import Trial from "./Trial.svelte";

test("a trial that cannot be read says so and is read again", async () => {
  const error = { code: "internal", detail: "x", field: null, shortage: null } as const;
  const read = vi.spyOn(commands, "getTrial").mockResolvedValue({ status: "error", error });
  render(Trial);
  await screen.findByText("시험 결과를 불러오지 못했어요");
  read.mockRestore();
  await fireEvent.click(screen.getByRole("button", { name: "다시 시도" }));
  expect(await screen.findByRole("heading", { level: 1 })).toBeTruthy();
  expect(screen.queryByText("시험 결과를 불러오지 못했어요")).toBeNull();
});
