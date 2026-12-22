import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test, vi } from "vitest";
import { commands, type ProblemFile } from "$lib/api";
import InApp from "$lib/testing/InApp.svelte";
import { giveSize } from "$lib/testing/size";
import type { Component } from "svelte";
import Originals from "./Originals.svelte";

test("an original left behind is not to be deleted, and can be shown in its folder", async () => {
  giveSize();
  const show = vi.spyOn(commands, "showProblemFile");
  const path = "D:\\가족사진\\2019\\.potoa-7-1.바다.jpg.bak";
  const files: ProblemFile[] = [{ path, code: "originalLeft", file: null }];
  render(InApp, { of: Originals as Component, files });
  expect(screen.getByText(/지우지 마세요/)).toBeTruthy();
  await fireEvent.click(screen.getByRole("button", { name: "목록 보기" }));
  await fireEvent.click(await screen.findByRole("button", { name: "폴더에서 보기" }));
  expect(show).toHaveBeenCalledWith(path);
});
