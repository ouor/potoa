<script lang="ts">
  import { CommandError, commands, type Tag, type TagDefinition } from "$lib/api";
  import { attempt, library } from "$lib/app/library.svelte";
  import { say, sayError } from "$lib/app/toasts.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { durationText, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import { onDestroy, untrack } from "svelte";
  import CriteriaFields from "./CriteriaFields.svelte";
  import { definitionOf, problemsIn, problemsOf, sameQuestion, type Problems } from "./definition";
  import { tagsView } from "./view.svelte";

  /** Changing the question of a tag, in the list (S4) and beside its trial result (S6). */
  type Props = {
    tag: Tag;
    /** The trial of the new question has started. */
    ontrial: () => void;
  };
  let { tag, ontrial }: Props = $props();

  const saved = $derived(definitionOf(tag));
  let edited = $state.raw<TagDefinition | null>(null);
  let refused = $state.raw<Problems>({});
  let busy = $state(false);

  const definition = $derived(edited ?? saved);
  const changed = $derived(edited !== null && !sameQuestion(edited, saved));
  const problems = $derived({ ...refused, ...problemsOf(definition, library.tags, tag) });
  const valid = $derived(Object.keys(problems).length === 0);

  $effect(() => {
    const unsaved = changed;
    untrack(() => (tagsView.unsaved = unsaved));
  });
  onDestroy(() => (tagsView.unsaved = false));

  /** Only tags that are asked alone have a time of their own. */
  let seconds = $state<number | null>(null);
  $effect(() => {
    const { id, edited, builtin } = tag;
    seconds = null;
    if (builtin && !edited) return;
    void commands.estimateApply(id, { type: "everything" }).then((answer) => {
      if (answer.status === "ok" && id === tag.id) seconds = answer.data.seconds ?? null;
    });
  });

  async function tryIt() {
    if (!valid) return;
    busy = true;
    await trial.remember(tag.id);
    const answer = await commands.updateTag(tag.id, definition);
    if (answer.status === "error") {
      busy = false;
      refused = problemsIn(answer.error) ?? {};
      if (Object.keys(refused).length === 0) sayError(new CommandError(answer.error));
      return;
    }
    tagsView.unsaved = false;
    edited = null;
    library.changed(true);
    const started = await trial.start(tag.id);
    busy = false;
    if (started) ontrial();
  }

  async function reset() {
    const before = saved;
    const { id, name } = tag;
    if ((await attempt(commands.resetTag(id))) === undefined) return;
    edited = null;
    library.changed(true);
    say(`${josa(name, "을/를")} 처음 기준으로 되돌렸어요`, {
      label: "취소",
      run: async () => {
        await attempt(commands.updateTag(id, before));
        library.changed(true);
      },
    });
  }
</script>

<section class="editor" aria-label="{tag.name}의 기준">
  <div class="line">
    <h3>기준</h3>
    {#if tag.builtin && tag.edited}
      <Button size="s" variant="ghost" onclick={reset}>처음 기준으로</Button>
    {/if}
  </div>
  <CriteriaFields
    {definition}
    {problems}
    onchange={(next) => {
      edited = next;
      refused = {};
    }}
  />
  <p class="meta">
    기준을 바꾸면 {photoCount(trial.size)}으로 시험한 뒤, 이 태그만 따로 분석해요. 전체에 적용하는
    시간은 {seconds === null ? "시험한 뒤에 알려드려요" : `${durationText(seconds)}이에요`}
  </p>
  <Button
    variant={changed && valid ? "primary" : "secondary"}
    disabled={!changed || !valid || trial.running}
    busy={busy && "준비하는 중"}
    onclick={tryIt}
  >
    바꾼 기준으로 {photoCount(trial.size)} 시험
  </Button>
  {#if trial.running}
    <p class="meta">지금 하는 시험이 끝나면 누를 수 있어요</p>
  {/if}
</section>

<style>
  .editor {
    display: grid;
    gap: var(--sp-4);
  }

  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: var(--h-s);
  }
</style>
