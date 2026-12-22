<script lang="ts">
  import { commands, type Tag } from "$lib/api";
  import { changedQuietly } from "$lib/app/changes";
  import { attempt, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { photoCount, valuesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";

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
  <h1>어떤 사진을 찾고 싶나요?</h1>
  <p>켠 태그로 사진을 찾을 수 있어요. 꺼 둔 태그도 함께 분석하니 나중에 켜면 바로 쓸 수 있어요</p>
</header>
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
<p class="meta">
  태그를 꺼도 분석 시간은 줄지 않아요. 사람 이름은 태그가 아니어도 찾을 수 있어요. 날짜와 장소는
  사진에 적혀 있으면 찾을 수 있어요
</p>
<div class="buttons">
  <Button variant="primary" size="l" busy={starting && "준비하는 중"} onclick={next}>
    {trial.overview?.finished || trial.running ? "다음" : `${photoCount(trial.size)}으로 시험하기`}
  </Button>
  <Button variant="ghost" size="l" onclick={() => setup.go("models")}>이전</Button>
</div>
{#if !trial.overview?.finished && !trial.running}
  <p class="meta">
    모든 사진을 분석하기 전에 {photoCount(trial.size)}만 먼저 해 보고, AI가 맞게 했는지 확인해요{trial.why
      ? `. ${trial.why}`
      : ""}
  </p>
{/if}

<style>
  ul {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: var(--sp-10);
  }

  li {
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--line);
  }
</style>
