// Writes src/lib/api/bindings.ts from the Rust commands and types.
import { spawnSync } from "node:child_process";

const run = spawnSync("cargo", ["test", "-p", "potoa-app", "--lib", "typescript_bindings"], {
  stdio: "inherit",
  env: { ...process.env, UPDATE_BINDINGS: "1" },
});
process.exit(run.status ?? 1);
