<script lang="ts">
  import { commands, type Tag } from "$lib/api";
  import { changedQuietly } from "$lib/app/changes";
  import { attempt, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { BEFORE_TRIAL, trial } from "$lib/app/trial.svelte";
  import { photoCount, valuesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import Faces from "./Faces.svelte";

  /** Step 3: which tags to search by. All nine are analyzed either way. */
  trial.follow();
  const tags = $derived(library.tags.filter((tag) => tag.builtin));

  /** Said better than by the values. */
  const HELP: Record<string, string> = {
    kind: "일반 사진, 스크린샷, 문서·영수증. 다른 태그의 바탕이라 끌 수 없어요",
    food: "음식이 보이는 사진",
    selfie: "직접 찍은 얼굴 사진",
    pet: "개나 고양이가 보이는 사진",
    poor: "잘 안 나온 사진 골라내기",
  };

  async function toggle(tag: Tag, on: boolean) {
    if ((await attempt(commands.setTagEnabled(tag.id, on))) !== undefined) changedQuietly();
  }

  let starting = $state(false);
  async function next() {
    if (!trial.running && !trial.overview?.finished) {
      starting = true;
      const started = await trial.start(null);
      starting = false;
      if (!started) return;
    }
    setup.go("trial");
  }
</script>

<header>
  <h1>무엇으로 사진을 찾을까요?</h1>
</header>
<Faces />
<p class="sub">
  켠 태그로 사진을 찾을 수 있어요. 꺼 둔 태그도 함께 분석하니 나중에 켜면 바로 쓸 수 있어요
</p>
{#if library.error && tags.length === 0}
  <LoadProblem title="태그를 불러오지 못했어요" />
{/if}
<ul>
  {#each tags as tag (tag.id)}
    <li>
      <Checkbox
        checked={tag.enabled}
        disabled={tag.alwaysOn}
        help={HELP[tag.builtin ?? ""] ?? valuesText(tag)}
        onchange={(on) => toggle(tag, on)}
      >
        <b>{tag.name}</b>
      </Checkbox>
    </li>
  {/each}
</ul>
<p class="meta">날짜와 장소는 사진에 적혀 있으면 태그 없이도 찾을 수 있어요</p>
<div class="foot">
  {#if !trial.overview?.finished && !trial.running}
    <p class="meta">
      {BEFORE_TRIAL}{trial.why ? `. ${trial.why}` : ""}
    </p>
  {/if}
  <div class="buttons">
    <Button variant="primary" size="l" busy={starting && "준비하는 중"} onclick={next}>
      {trial.overview?.finished || trial.running
        ? "다음"
        : `${photoCount(trial.size)}으로 시험하기`}
    </Button>
    <Button variant="ghost" size="l" onclick={() => setup.go("models")}>이전</Button>
  </div>
</div>

<style>
  ul {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: var(--sp-10);
  }

  /* In sight on a low window too. */
  .foot {
    display: grid;
    position: sticky;
    bottom: 0;
    gap: var(--sp-3);
    margin-bottom: calc(-1 * var(--sp-6));
    padding: var(--sp-4) 0 var(--sp-6);
    border-top: 1px solid var(--line);
    background: var(--bg);
  }

  li {
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--line);
  }
</style>
