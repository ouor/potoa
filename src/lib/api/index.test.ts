import { expect, test, vi } from "vitest";
import { CommandError, commands, unwrap } from ".";
import { mockCommands } from "./mock";

vi.mock("./mock", () => ({
  mockCommands: { listTags: vi.fn(), listFolders: vi.fn() },
}));

test("a command that throws answers with an internal error", async () => {
  vi.mocked(mockCommands.listTags).mockRejectedValue(new TypeError("no connection"));
  expect(await commands.listTags()).toMatchObject({
    status: "error",
    error: { code: "internal", detail: "TypeError: no connection" },
  });
});

test("arguments that Tauri refuses are an invalid input", async () => {
  const refused = { status: "error", error: "invalid args" } as never;
  vi.mocked(mockCommands.listFolders).mockResolvedValue(refused);
  expect(await commands.listFolders()).toMatchObject({ error: { code: "invalidInput" } });
});

test("unwrap gives the data or throws the typed error", async () => {
  await expect(unwrap(Promise.resolve({ status: "ok", data: 3 }))).resolves.toBe(3);

  const error = { code: "notImplemented", detail: "x", field: null, shortage: null } as const;
  const failed = unwrap(Promise.resolve({ status: "error", error }));
  await expect(failed).rejects.toBeInstanceOf(CommandError);
  await expect(failed).rejects.toMatchObject({ error });
});
