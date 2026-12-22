<script lang="ts">
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { pictureUrl, type GuessAnswer } from "$lib/api";
  import { isTyping } from "$lib/app/keys";
  import { findValue, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import { maker } from "./maker.svelte";

  /** One photo at a time, answered with 1, 2 and 3 (TAG-5). */
  const question = $derived(maker.questions[maker.at]);
  const title = $derived.by(() => {
    const { tag } = maker;
    if (!tag || !question) return "";
    if (tag.kind === "yesNo") return `${tag.name} 사진인가요?`;
    const label = findValue(tag, question.guess)?.label ?? "";
    return `${tag.name}: ‘${label}’${josa.pick(label, "이/가")} 맞나요?`;
  });
  const ANSWERS: { answer: GuessAnswer; label: string }[] = [
    { answer: "right", label: "맞음" },
    { answer: "wrong", label: "아님" },
    { answer: "unknown", label: "모르겠음" },
  ];

  function keydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.ctrlKey || event.altKey || event.repeat) return;
    if (isTyping(event)) return;
    const key = /^(?:Digit|Numpad)([123])$/.exec(event.code)?.[1];
    const chosen = ANSWERS[Number(key) - 1];
    if (chosen) void maker.answer(chosen.answer);
    else if (event.key === "ArrowLeft") maker.back();
    else return;
    event.preventDefault();
  }
  const nextPhoto = $derived(maker.questions[maker.at + 1]?.photo);
</script>

<svelte:window onkeydown={keydown} />

<header>
  <h1>{title}</h1>
  <p class="sub">AI가 헷갈린 사진만 골랐어요. 답을 보고 기준을 다듬어요</p>
</header>
{#if question}
  <div class="question">
    <div class="photo">
      <img src={pictureUrl("full", question.photo)} alt="{maker.at + 1}번째 사진" />
    </div>
    {#if nextPhoto !== undefined}
      <img class="next" src={pictureUrl("full", nextPhoto)} alt="" />
    {/if}
    <div class="answers">
      <b role="status">{maker.at + 1} / {photoCount(maker.questions.length)}</b>
      <ProgressBar value={maker.at} max={maker.questions.length} label="답한 사진" />
      <div class="buttons">
        {#each ANSWERS as { answer, label }, i (answer)}
          <Button
            size="l"
            variant={i === 0 ? "primary" : "secondary"}
            aria-pressed={maker.answers[maker.at] === answer}
            onclick={() => maker.answer(answer)}
          >
            <span class="grow">{label}</span><Kbd>{i + 1}</Kbd>
          </Button>
        {/each}
      </div>
      <div class="buttons last">
        <Button variant="ghost" icon={Undo2} disabled={maker.at === 0} onclick={() => maker.back()}>
          <span class="grow">앞 사진으로</span><Kbd>←</Kbd>
        </Button>
        <Button variant="ghost" onclick={() => maker.stopAsking()}>
          <span class="grow">그만 답하고 넘어가기</span>
        </Button>
      </div>
    </div>
  </div>
{/if}

<style>
  header {
    padding: 0 var(--page-x) var(--sp-3);
  }

  .question {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: var(--sp-8);
    min-height: 0;
    padding: var(--sp-2) var(--page-x) var(--sp-6);
  }

  .photo {
    min-height: 0;
    overflow: hidden;
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .photo img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  /* Loads the next photo ahead. */
  .next {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }

  .answers {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  .buttons {
    display: grid;
    gap: var(--sp-3);
    margin-top: var(--sp-2);
  }

  .buttons :global(.content) {
    width: 100%;
  }

  .last {
    gap: var(--sp-2);
    margin-top: auto;
  }

  .grow {
    flex: 1;
    text-align: start;
  }

  @media (max-width: 1159px) {
    .question {
      grid-template-columns: minmax(0, 1fr) 240px;
      gap: var(--sp-6);
    }
  }
</style>
