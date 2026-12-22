/** Which screen is open. The menu holds six; `jobs` opens from the status bar. */
export type Menu = "photos" | "review" | "people" | "tags" | "save" | "settings";
export type Screen = Menu | "jobs";

class Navigation {
  screen = $state<Screen>("photos");

  open(screen: Screen) {
    this.screen = screen;
  }
}

export const navigation = new Navigation();
