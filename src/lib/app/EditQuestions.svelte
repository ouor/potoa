<script lang="ts">
  import { commands, pictureUrl, type EditQuestion, type PairAnswer } from "$lib/api";
  import { count } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import { attempt, library } from "./library.svelte";
  import { say } from "./toasts.svelte";

  /** "같은 사진을 편집한 것인가요?", one pair after the other (EX-12). */
  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  let questions = $state.raw<EditQuestion[] | null>(null);
  let at = $state(0);
  let working = $state(false);
  const question = $derived(questions?.[at]);

  $effect(() => {
    if (!open) return;
    [questions, at] = [null, 0];
    void attempt(commands.listEditQuestions()).then((all) => {
      if (all?.length) questions = all;
      else onclose();
    });
  });

  const ANSWERS: { value: PairAnswer; label: string }[] = [
    { value: "same", label: "맞음" },
    { value: "different", label: "다른 사진" },
    { value: "unknown", label: "모르겠음" },
  ];

  async function answer(value: PairAnswer) {
    if (!question || !questions || working) return;
    working = true;
    const done = await attempt(commands.answerEditQuestion(question, value));
    working = false;
    if (done === undefined) return;
    if (at + 1 < questions.length) return void at++;
    library.changed(true);
    onclose();
    say("편집한 사진을 모두 확인했어요");
  }

  function close() {
    if (at > 0) library.changed(true);
    onclose();
  }

  function keydown(event: KeyboardEvent) {
    const key = /^(?:Digit|Numpad)([123])$/.exec(event.code)?.[1];
    const chosen = ANSWERS[Number(key) - 1];
    if (!open || !key || !chosen || event.repeat || event.ctrlKey) return;
    event.preventDefault();
    void answer(chosen.value);
  }
</script>

<svelte:window onkeydown={keydown} />

<Dialog
  open={open && question !== undefined}
  onclose={close}
  title="같은 사진을 편집한 것인가요?"
  wide
>
  {#if question && questions}
    <p class="meta">{count(questions.length)}개 중 {count(at + 1)}번째</p>
    <div class="pair">
      {#each [{ photo: question.oldPhoto, label: "전에 있던 사진" }, { photo: question.newPhoto, label: "지금 있는 사진" }] as side (side.label)}
        <figure>
          <img src={pictureUrl("tile", side.photo)} alt="" />
          <figcaption class="sub">{side.label}</figcaption>
        </figure>
      {/each}
    </div>
    <p class="sub">맞으면 전에 확인한 태그와 정한 날짜를 이어받아요</p>
  {/if}
  {#snippet actions()}
    {#each [...ANSWERS].reverse() as choice (choice.value)}
      <Button
        variant={choice.value === "same" ? "primary" : "secondary"}
        disabled={working}
        onclick={() => answer(choice.value)}
      >
        {choice.label}<Kbd>{ANSWERS.indexOf(choice) + 1}</Kbd>
      </Button>
    {/each}
  {/snippet}
</Dialog>

<style>
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-4);
  }

  img {
    display: block;
    width: 100%;
    height: 280px;
    border-radius: var(--r-m);
    background: var(--surface-1);
    object-fit: contain;
  }

  figure {
    margin: 0;
  }

  figcaption {
    padding-top: var(--sp-2);
    text-align: center;
  }
</style>
