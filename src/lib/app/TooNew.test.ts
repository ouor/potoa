import { render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, type AppError } from "$lib/api";
import App from "../../App.svelte";

afterEach(() => vi.restoreAllMocks());

test("a library of a newer version asks for an update, and offers nothing that loses it", async () => {
  const error = { code: "databaseTooNew" } as AppError;
  vi.spyOn(commands, "getSettings").mockResolvedValue({ status: "error", error });
  render(App);
  await screen.findByRole("heading", { name: /더 새 버전의/ });
  expect(screen.getByText(/업데이트/)).toBeTruthy();
  const buttons = screen.getAllByRole("button").map((button) => button.textContent.trim());
  expect(buttons).toEqual(["종료"]);
});
