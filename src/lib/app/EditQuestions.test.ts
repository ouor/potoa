import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import InApp from "$lib/testing/InApp.svelte";
import type { Component } from "svelte";
import EditQuestions from "./EditQuestions.svelte";

test("a photo without a picture can still be compared", async () => {
  const pairs = [{ oldPhoto: 3, newPhoto: 4 }];
  vi.spyOn(commands, "listEditQuestions").mockResolvedValue({ status: "ok", data: pairs });
  render(InApp, { of: EditQuestions as Component, open: true, onclose: () => {} });
  expect(await screen.findAllByText(/\d×[\d,]+$/)).toHaveLength(2);
  expect(screen.getAllByText(/\.(jpe?g|heic)$/i)).toHaveLength(2);
  const old = document.querySelector("figure img");
  await fireEvent.error(old as Element);
  expect(screen.getByText("이전 그림이 없어요")).toBeTruthy();
  expect(document.querySelectorAll("figure img")).toHaveLength(1);
});
