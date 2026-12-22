/** Letter shortcuts stay quiet while the user types or a dialog or menu is open. */
export function isTyping(event: KeyboardEvent): boolean {
  if (event.isComposing) return true;
  const target = event.target;
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest("input:not([type=checkbox]), textarea, select, [contenteditable]"))
    return true;
  return (
    document.querySelector("[role=dialog], [role=alertdialog], [role=menu], [role=listbox]") !==
    null
  );
}

/** The key by its place, so that it also works with a Korean input method. */
export function letter(event: KeyboardEvent): string | null {
  if (event.ctrlKey || event.altKey || event.metaKey) return null;
  return /^Key([A-Z])$/.exec(event.code)?.[1] ?? null;
}
