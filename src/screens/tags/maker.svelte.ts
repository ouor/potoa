import {
  CommandError,
  commands,
  type DraftOutcome,
  type GuessAnswer,
  type Tag,
  type TagDefinition,
  type TagId,
  type TagQuestion,
} from "$lib/api";
import { changedQuietly } from "$lib/app/changes";
import { attempt, library } from "$lib/app/library.svelte";
import { say, sayError } from "$lib/app/toasts.svelte";
import { trial } from "$lib/app/trial.svelte";
import {
  definitionOf,
  emptyDefinition,
  problemsIn,
  sameQuestion,
  type Problems,
} from "./definition";
import { tagsView } from "./view.svelte";

export type Step = "request" | "draft" | "trial" | "questions" | "revise";
export type Redirect = Extract<DraftOutcome, { type: "redirect" }>;

/** Making a tag (S5). It outlives the screen, so that one can look at photos in between. */
class Maker {
  step = $state<Step>("request");
  request = $state("");
  drafting = $state(false);
  redirect = $state.raw<Redirect | null>(null);
  /** A draft was wanted, and the AI that writes it was never downloaded. */
  lacksModel = $state(false);
  /** Why the form is empty. */
  failed = $state(false);
  definition = $state.raw<TagDefinition>(emptyDefinition());
  refused = $state.raw<Problems>({});
  busy = $state(false);

  /** Set once the tag is stored, right before its first trial. */
  id = $state<TagId | null>(null);
  /** A finished tag whose words are changed. */
  existing = $state(false);

  questions = $state.raw<TagQuestion[]>([]);
  at = $state(0);
  answers = $state.raw<GuessAnswer[]>([]);
  revision = $state.raw<TagDefinition | null>(null);
  #asked = false;
  /** The definition the tag had, to notice changes made elsewhere. */
  #stored = "";

  tag = $derived(this.id === null ? undefined : library.tag(this.id));
  /** Written, but not in the library yet. */
  unsaved = $derived(this.step === "draft" && this.id === null);

  #restored = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** Brings back what was written before the app was closed. */
  async restore() {
    if (this.#restored) return;
    this.#restored = true;
    const answer = await commands.getUnfinishedTag();
    if (answer.status === "error" || !answer.data?.definition) return;
    // Meanwhile another one may have been started.
    if (this.step !== "request" || this.request || this.drafting) return;
    this.request = answer.data.request;
    this.write(answer.data.definition);
  }
  /** Keeps the draft for the next start of the app, a moment after the last key. */
  #keep() {
    clearTimeout(this.#timer);
    if (!this.unsaved) return;
    const { request, definition } = this;
    this.#timer = setTimeout(() => void commands.keepUnfinishedTag({ request, definition }), 500);
  }
  /** Throws the draft away. Returns what brings it back. */
  discard(): () => void {
    const { request, definition } = this;
    this.#clear();
    clearTimeout(this.#timer);
    void commands.keepUnfinishedTag(null);
    return () => {
      this.#clear();
      this.request = request;
      this.write(definition);
    };
  }

  /** From the beginning, unless something was left unfinished. */
  begin(request?: string) {
    if (request === undefined && this.unsaved) return;
    this.#clear();
    this.request = request ?? "";
  }

  /** A stored tag that was not tried, or one to change. */
  resume(tag: Tag) {
    const stored = JSON.stringify(definitionOf(tag));
    // The menu may have led away from it in the middle.
    if (this.id === tag.id && this.step !== "request" && this.#stored === stored) return;
    this.#clear();
    this.#stored = stored;
    this.id = tag.id;
    this.existing = !tag.draft;
    this.definition = definitionOf(tag);
    this.step = "draft";
  }

  #clear() {
    this.step = "request";
    this.request = "";
    this.redirect = null;
    this.lacksModel = false;
    this.failed = false;
    this.definition = emptyDefinition();
    this.refused = {};
    this.id = null;
    this.existing = false;
    this.#forgetAnswers();
    this.#asked = false;
  }
  #forgetAnswers() {
    this.questions = [];
    this.answers = [];
    this.at = 0;
    this.revision = null;
  }

  async draft(insist = false) {
    const request = this.request.trim();
    if (!request || this.drafting) return;
    this.drafting = true;
    this.redirect = null;
    this.lacksModel = false;
    const answer = await commands.draftTag(request, insist);
    this.drafting = false;
    // Meanwhile the user may have gone on without it.
    if (this.step !== "request" || this.request.trim() !== request) return;
    if (answer.status === "ok" && answer.data.type === "redirect") {
      this.redirect = answer.data;
      return;
    }
    if (answer.status === "error" && answer.error.code === "modelMissing") {
      this.lacksModel = true;
      return;
    }
    const isDraft = answer.status === "ok" && answer.data.type === "draft";
    this.write(isDraft && answer.data.type === "draft" ? answer.data.definition : null);
    this.failed = !isDraft;
  }

  write(definition: TagDefinition | null) {
    this.definition = definition ?? emptyDefinition();
    this.failed = false;
    this.step = "draft";
    this.#keep();
  }

  change(definition: TagDefinition) {
    this.definition = definition;
    this.refused = {};
    this.#keep();
  }

  /** Stores the tag and tries it. */
  async tryIt(definition = this.definition) {
    this.busy = true;
    const { tag } = this;
    // Only other words, such as the name: the results stay.
    const isSame = tag !== undefined && sameQuestion(definition, definitionOf(tag));
    // Storing the tag forgets the kept draft, which must not come back after that.
    clearTimeout(this.#timer);
    const answer = await (this.id === null
      ? commands.createTag(definition)
      : commands.updateTag(this.id, definition));
    if (answer.status === "error") {
      this.busy = false;
      this.#keep();
      this.refused = problemsIn(answer.error) ?? {};
      if (Object.keys(this.refused).length === 0) sayError(new CommandError(answer.error));
      return;
    }
    this.definition = definition;
    this.id = answer.data.id;
    this.#stored = JSON.stringify(definitionOf(answer.data));
    library.changed(true);
    if (this.existing && isSame) {
      this.busy = false;
      say("바꾼 내용을 저장했어요");
      tagsView.openList(this.id);
      return this.#clear();
    }
    if (isSame && trial.has(this.id)) this.finish();
    else if (await trial.start(this.id)) this.step = "trial";
    this.busy = false;
  }

  /** The trial is over: ask about the photos the AI was not sure of, once. */
  async tried() {
    if (this.id === null || this.step !== "trial") return;
    if (this.#asked || this.existing) return this.finish();
    const questions = await attempt(commands.listTagQuestions(this.id));
    if (this.step !== "trial") return;
    if (!questions?.length) return this.finish();
    this.#asked = true;
    this.#forgetAnswers();
    this.questions = questions;
    this.step = "questions";
  }

  /** The guess is a value; the question on screen for a yes/no tag is always "is it one?". */
  #aboutGuess(question: TagQuestion, answer: GuessAnswer): GuessAnswer {
    const role = this.tag?.values.find((value) => value.id === question.guess)?.role;
    if (role !== "no" || answer === "unknown") return answer;
    return answer === "right" ? "wrong" : "right";
  }

  async answer(answer: GuessAnswer) {
    const { id, questions, at } = this;
    const question = questions[at];
    if (!question || id === null || this.busy) return;
    this.busy = true;
    const before = this.answers[at];
    if (before && before !== "unknown" && answer === "unknown")
      await attempt(commands.setTagValue([question.photo], id, null));
    const outcome = commands.answerTagQuestion(id, question, this.#aboutGuess(question, answer));
    const done = (await attempt(outcome)) !== undefined;
    this.busy = false;
    // Meanwhile another tag may have been opened.
    if (!done || this.questions !== questions) return;
    this.answers = [...this.answers.slice(0, at), answer, ...this.answers.slice(at + 1)];
    if (at + 1 < questions.length) this.at = at + 1;
    else await this.stopAsking();
  }
  back() {
    if (this.at > 0 && !this.busy) this.at--;
  }

  /** Lets the AI use the answers for a better question. */
  async stopAsking() {
    if (this.id === null || !this.tag || this.busy) return;
    changedQuietly();
    if (!this.answers.some((answer) => answer !== "unknown")) return this.finish();
    this.busy = true;
    this.step = "revise";
    const answer = await commands.suggestRevision(this.id);
    this.busy = false;
    if (this.step !== "revise") return;
    if (answer.status === "error") {
      say("기준을 다듬지 못했어요. 답한 것은 남아 있고, 기준은 직접 고칠 수 있어요");
      return this.finish();
    }
    if (!answer.data || sameQuestion(answer.data, this.definition)) return this.finish();
    this.revision = answer.data;
  }

  editRevision() {
    if (this.revision) this.definition = this.revision;
    this.step = "draft";
  }

  /** On to the result of the trial (S6). */
  finish() {
    const { id } = this;
    this.#clear();
    tagsView.openTrial(id);
  }
}

export const maker = new Maker();
