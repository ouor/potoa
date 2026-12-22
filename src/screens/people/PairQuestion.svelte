<script lang="ts">
  import {
    commands,
    type PairAnswer,
    type PairQuestion,
    type PairSide,
    type SeenGroup,
  } from "$lib/api";
  import { Answers } from "$lib/app/answers.svelte";
  import { change } from "$lib/app/changes";
  import { answerKey, isTyping } from "$lib/app/keys";
  import { followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { count, photoCount, rangeText, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";

  /** `questions`: how many wait, this one included. */
  let { questions }: { questions: number } = $props();

  let question = $state.raw<PairQuestion | null>(null);
  /** The most that waited at once: an undo or a new group moves the number back. */
  let total = $state(0);
  $effect.pre(() => {
    if (questions > total) total = questions;
  });
  const answers = new Answers<"pair">();
  /** What `library.made` was when `question` was asked for. */
  let asOf = $state(0);
  const open = $derived(answers.isOpen("pair", asOf));
  let wide = $state(0);

  /** Groups that are made again meanwhile do not change the question below the pointer. */
  let isWanted = true;
  followLibrary(async (isCurrent, own) => {
    if (own) isWanted = true;
    if (!isWanted) return;
    const asked = library.made;
    const next = await commands.nextPairQuestion();
    if (!isCurrent()) return;
    question = next.status === "ok" ? next.data : null;
    asOf = asked;
    isWanted = question === null;
  });

  const ANSWERS: { value: PairAnswer; label: string; toast: string }[] = [
    { value: "same", label: "같음", toast: "같은 사람으로 합쳤어요" },
    { value: "different", label: "다름", toast: "다른 사람으로 기억할게요" },
    { value: "unknown", label: "모르겠음", toast: "이 질문은 넘어갈게요" },
  ];

  const seen = ({ cluster, faces }: PairSide): SeenGroup => ({
    group: { type: "cluster", id: cluster },
    faces,
  });

  async function answer(chosen: (typeof ANSWERS)[number]) {
    if (!question || !open) return;
    const [a, b] = question.sides;
    const recorded = await answers.give(
      "pair",
      change(commands.answerPairQuestion([seen(a), seen(b)], chosen.value), () => chosen.toast),
    );
    // The groups may have changed meanwhile: ask what there is now.
    if (recorded) return;
    isWanted = true;
    library.changed(false);
  }

  function keydown(event: KeyboardEvent) {
    if (isTyping(event) || navigation.viewer) return;
    const chosen = ANSWERS[(answerKey(event) ?? 0) - 1];
    if (!chosen) return;
    event.preventDefault();
    void answer(chosen);
  }

  const dates = ({ dates }: PairSide) =>
    dates ? `${SOURCE_NAMES[dates.from.source]} ${rangeText(dates.from.value, dates.to)}` : "";
</script>

<svelte:window onkeydown={keydown} bind:innerWidth={wide} />

{#snippet side(shown: PairSide)}
  <div class="side">
    <div class="faces">
      {#each shown.faces.slice(0, wide >= 1600 ? 4 : 2) as face (face)}
        <FaceImage {face} size={104} />
      {/each}
    </div>
    <p><b>{shown.name ?? "이름 없음"}</b> <span class="meta">{photoCount(shown.photos)}</span></p>
    <p class="meta dates">{dates(shown)}</p>
  </div>
{/snippet}

{#if question}
  <section aria-label="같은 사람인가요?">
    {@render side(question.sides[0])}
    <div class="ask">
      <h2>같은 사람인가요?</h2>
      <p class="meta">{count(total)}개 중 {count(total - questions + 1)}번째</p>
      {#if question.yearsApart}<p class="sub">{question.yearsApart}년 차이가 나요</p>{/if}
    </div>
    {@render side(question.sides[1])}
    <div class="answers">
      {#each ANSWERS as choice, index (choice.value)}
        <Button disabled={!open} onclick={() => answer(choice)}>
          <span>{choice.label}</span><Kbd>{index + 1}</Kbd>
        </Button>
      {/each}
    </div>
  </section>
{/if}

<style>
  section {
    display: grid;
    grid-template-columns: 1fr auto 1fr auto;
    align-items: center;
    gap: var(--sp-6);
    padding: 20px var(--sp-6);
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .side {
    display: grid;
    gap: var(--sp-1);
  }

  .faces {
    display: flex;
    gap: var(--sp-2);
    padding-bottom: var(--sp-1);
  }

  .dates {
    min-height: var(--lh-13);
  }

  .ask {
    text-align: center;
  }

  .answers {
    display: grid;
    gap: var(--sp-2);
    min-width: 132px;
  }

  .answers :global(.content) {
    justify-content: space-between;
    width: 100%;
  }

  @media (max-width: 1159px) {
    section {
      gap: var(--sp-4);
      padding: var(--sp-4);
    }

    .faces :global(.face) {
      width: 84px !important;
      height: 84px !important;
    }
  }
</style>
