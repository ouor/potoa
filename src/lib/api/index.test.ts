import { expect, test } from "vitest";
import { CommandError, unwrap } from ".";

test("unwrap gives the data or throws the typed error", async () => {
  await expect(unwrap(Promise.resolve({ status: "ok", data: 3 }))).resolves.toBe(3);

  const error = { code: "notImplemented", detail: "x", field: null, shortage: null } as const;
  const failed = unwrap(Promise.resolve({ status: "error", error }));
  await expect(failed).rejects.toBeInstanceOf(CommandError);
  await expect(failed).rejects.toMatchObject({ error });
});
