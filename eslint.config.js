import js from "@eslint/js";
import svelte from "eslint-plugin-svelte";
import globals from "globals";
import ts from "typescript-eslint";
import svelteConfig from "./svelte.config.js";

export default ts.config(
  {
    ignores: [
      "dist",
      "docs",
      "external",
      "target",
      "test",
      ".local",
      "src-tauri",
      "src/lib/api/bindings.ts",
    ],
  },
  js.configs.recommended,
  ts.configs.strict,
  svelte.configs.recommended,
  svelte.configs.prettier,
  { languageOptions: { globals: { ...globals.browser, ...globals.node } } },
  {
    files: ["**/*.svelte", "**/*.svelte.ts"],
    languageOptions: { parserOptions: { parser: ts.parser, svelteConfig } },
    // Sets and maps here are replaced and never changed: thousands of photos in one
    // signal instead of a signal each.
    rules: { "svelte/prefer-svelte-reactivity": "off" },
  },
  {
    files: ["src/**"],
    ignores: ["src/lib/api/**"],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          paths: [
            {
              name: "@lucide/svelte",
              message: "Import one icon, @lucide/svelte/icons/<name>: all of them slow tests down.",
            },
          ],
          patterns: [
            {
              group: ["@tauri-apps/*", "**/api/bindings", "**/api/mock"],
              message: "Use $lib/api instead.",
            },
          ],
        },
      ],
    },
  },
);
