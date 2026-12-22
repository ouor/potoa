import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test, vi } from "vitest";
import type { ProblemFile } from "$lib/api";
import InApp from "$lib/testing/InApp.svelte";
import { giveSize } from "$lib/testing/size";
import type { Component } from "svelte";
import Originals from "./Originals.svelte";

test("an original left behind is not to be deleted, and its folder can be found", async () => {
  giveSize();
  const writeText = vi.fn().mockResolvedValue(undefined);
  vi.stubGlobal("navigator", Object.assign(navigator, { clipboard: { writeText } }));
  const files: ProblemFile[] = [
    { path: "D:\\가족사진\\2019\\.potoa-7-1.바다.jpg.bak", code: "originalLeft", file: null },
  ];
  render(InApp, { of: Originals as Component, files });
  expect(screen.getByText(/지우지 마세요/)).toBeTruthy();
  await fireEvent.click(screen.getByRole("button", { name: "목록 보기" }));
  await fireEvent.click(await screen.findByRole("button", { name: "폴더 위치 복사" }));
  expect(writeText).toHaveBeenCalledWith("D:\\가족사진\\2019");
});
