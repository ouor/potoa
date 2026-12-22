import { toast } from "svelte-sonner";
import { errorWords } from "./errors";

const ID = "only-one";

/** One line at the bottom. A new one replaces the last. */
export function say(text: string, action?: { label: string; run: () => void }) {
  toast(text, {
    id: ID,
    duration: action ? 10_000 : 4_000,
    action: action && { label: action.label, onClick: action.run },
  });
}

export function sayError(error: unknown) {
  const { title, help } = errorWords(error);
  say(help ? `${title}. ${help}` : title);
}
