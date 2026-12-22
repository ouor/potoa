import { type SetupStep } from "$lib/api";
import { count, photoCount } from "$lib/text";
import { library } from "./library.svelte";
import { navigation, type Screen } from "./navigation.svelte";
import { emptyQuery } from "./query";
import { search } from "./search.svelte";
import { settings } from "./settings.svelte";
import { say } from "./toasts.svelte";
import { trial } from "./trial.svelte";

export const STEPS: { step: SetupStep; name: string }[] = [
  { step: "folder", name: "사진 폴더" },
  { step: "models", name: "사진을 알아보는 AI 받기" },
  { step: "tags", name: "찾고 싶은 태그" },
  {
    step: "trial",
    get name() {
      return `${photoCount(trial.size)} 먼저 해 보기`;
    },
  },
  { step: "apply", name: "모든 사진 분석하기" },
];
export const stepIndex = (step: SetupStep) => STEPS.findIndex((known) => known.step === step);

/** The first run (S1). How far it has come is a setting, so that it survives a restart. */
class Setup {
  open = $state(false);
  viewing = $state<SetupStep>("folder");
  /** `null`: finished. Then only the step for the programs is ever opened. */
  reached = $derived(settings.current?.setupStep ?? null);
  /** The step for the programs shows the one that drafts new tags, and nothing else. */
  forDrafts = $state(false);
  /** The user went on while photos were still being read. */
  #tellsWhenRead = $state(false);

  /** Once at the start of the app. Later steps wait behind a line above the photos. */
  begin() {
    if (this.reached === "folder") this.resume();
  }

  resume() {
    this.forDrafts = false;
    // The last step is one button below the result of the trial.
    this.viewing = this.reached === "apply" ? "trial" : (this.reached ?? "models");
    this.open = true;
  }

  go(step: SetupStep) {
    if (this.viewing === "folder" && this.#isReading()) this.#tellsWhenRead = true;
    this.forDrafts = false;
    this.viewing = step;
    this.reach(step);
  }

  /** Remembers progress, but never goes back. */
  reach(step: SetupStep) {
    if (this.reached && stepIndex(step) > stepIndex(this.reached))
      void settings.change({ setupStep: step });
  }

  leave(screen: Screen = "photos") {
    if (this.viewing === "folder" && this.#isReading()) this.#tellsWhenRead = true;
    this.open = false;
    navigation.open(screen);
  }

  /** The full analysis runs or was put off on purpose. */
  finish() {
    if (this.reached) void settings.change({ setupStep: null });
  }

  /** The programs alone, when something else needs them. */
  openModels(forDrafts = false) {
    this.forDrafts = forDrafts;
    this.viewing = "models";
    this.open = true;
  }

  /** Inside an effect of the app. */
  tellWhenRead() {
    if (!this.#tellsWhenRead || this.open || this.#isReading()) return;
    if (!library.jobs || !library.summary) return;
    this.#tellsWhenRead = false;
    const { photos, undated } = library.summary;
    const text = `사진 ${photoCount(photos)}을 읽었어요`;
    if (undated === 0) say(text);
    else
      say(`${text}. ${count(undated)}장은 날짜를 몰라요`, {
        label: "날짜 정하러 가기",
        run: showUndated,
      });
  }

  #isReading() {
    return library.jobs?.jobs.some((job) => job.kind === "import") ?? false;
  }
}

export const setup = new Setup();

/** The photos without a date, by folder, ready to get one. */
export function showUndated() {
  setup.open = false;
  void search.open({ ...emptyQuery, dates: [{ type: "unknown" }] });
  navigation.open("photos");
}
