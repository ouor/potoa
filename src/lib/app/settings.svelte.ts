import { commands, unwrap, type Settings } from "$lib/api";
import { sayError } from "./toasts.svelte";

class SettingsStore {
  current = $state.raw<Settings | null>(null);

  async load() {
    this.current = await unwrap(commands.getSettings());
    this.#showTheme();
  }

  /** Applies at once and is saved behind it. */
  async change(change: Partial<Settings>) {
    if (!this.current) return;
    const before = this.current;
    this.current = { ...before, ...change };
    this.#showTheme();
    try {
      await unwrap(commands.updateSettings(this.current));
    } catch (error) {
      this.current = before;
      this.#showTheme();
      sayError(error);
    }
  }

  isDismissed(notice: string) {
    return this.current?.dismissed.includes(notice) ?? false;
  }

  dismiss(notice: string) {
    const dismissed = this.current?.dismissed ?? [];
    return this.change({ dismissed: [...dismissed, notice] });
  }

  #showTheme() {
    const theme = this.current?.theme ?? "system";
    if (theme === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
  }
}

export const settings = new SettingsStore();
