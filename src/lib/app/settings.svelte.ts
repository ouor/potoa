import { commands, unwrap, type AppError, type Settings } from "$lib/api";
import { sayError } from "./toasts.svelte";

class SettingsStore {
  current = $state.raw<Settings | null>(null);

  /** Nothing works until the user goes back to a backup (SET-6). */
  damaged = $state(false);

  /** Why they could not be read, other than that. */
  error = $state.raw<AppError | null>(null);
  /** A newer version of the app made the library: no command works (PRD SET-6). */
  tooNew = $derived(this.error?.code === "databaseTooNew");

  /** What the app has stored. `current` is ahead of it while changes are being saved. */
  #saved: Settings | null = null;
  #saving: Promise<void> = Promise.resolve();

  async load() {
    const answer = await commands.getSettings();
    this.damaged = answer.status === "error" && answer.error.code === "databaseDamaged";
    this.error = answer.status === "error" && !this.damaged ? answer.error : null;
    if (answer.status === "error") return;
    this.current = this.#saved = answer.data;
    this.#showTheme();
  }

  /** Applies at once and is saved behind it, one change after another. */
  change(change: Partial<Settings>): Promise<void> {
    if (!this.current) return Promise.resolve();
    this.current = { ...this.current, ...change };
    this.#showTheme();
    return (this.#saving = this.#saving.then(() => this.#save(change)));
  }

  /** After a command that changed whether faces are looked for: no other setting does. */
  readFaces(): Promise<void> {
    return (this.#saving = this.#saving.then(async () => {
      const answer = await commands.getSettings();
      if (answer.status === "error" || !this.current || !this.#saved) return;
      const { facesEnabled } = answer.data;
      this.#saved = { ...this.#saved, facesEnabled };
      this.current = { ...this.current, facesEnabled };
    }));
  }

  async #save(change: Partial<Settings>) {
    const saved = this.#saved;
    if (!saved) return;
    const wanted = { ...saved, ...change };
    try {
      await unwrap(commands.updateSettings(wanted));
      this.#saved = wanted;
    } catch (error) {
      // Only this change goes back, unless a later one has replaced it already.
      const now = this.current ?? saved;
      const back = Object.entries(saved).filter(([name]) => {
        const key = name as keyof Settings;
        return key in change && now[key] === change[key];
      });
      this.current = { ...now, ...Object.fromEntries(back) };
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
