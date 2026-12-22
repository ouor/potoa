<script lang="ts">
  import { pictureUrl, type TagDefinition } from "$lib/api";
  import { trial } from "$lib/app/trial.svelte";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import { diffWordsWithSpace } from "diff";
  import { criteriaOf } from "./definition";
  import { maker } from "./maker.svelte";

  /** What the AI would change after the answers. Nothing happens before a choice. */
  const rows = $derived.by(() => {
    const { definition, revision } = maker;
    if (!revision) return [];
    const parts = (each: TagDefinition) => [
      ["AI에게 묻는 말", each.question],
      ...criteriaOf(each).map(({ label, criterion }) => [`‘${label}’의 기준`, criterion]),
    ];
    const before = parts(definition);
    return parts(revision).flatMap(([label = "", after = ""], i) => {
      const old = before[i]?.[1] ?? "";
      return old === after ? [] : [{ label, changes: diffWordsWithSpace(old, after) }];
    });
  });

  const answered = $derived.by(() => {
    const of = (answer: string) =>
      maker.questions.filter((_, i) => maker.answers[i] === answer).map(({ photo }) => photo);
    return [
      { label: "아님", photos: of("wrong") },
      { label: "맞음", photos: of("right") },
    ].filter(({ photos }) => photos.length > 0);
  });
  const count = $derived(answered.reduce((sum, { photos }) => sum + photos.length, 0));
</script>

{#if !maker.revision}
  <div class="title" role="status">
    <h1>답을 보고 기준을 다듬고 있어요</h1>
    <p class="sub">잠깐이면 돼요</p>
  </div>
{:else}
  <div class="title">
    <h1>기준을 이렇게 고칠까요?</h1>
    <p class="sub">답해 주신 {photoCount(count)}에 맞춰 고쳐 봤어요</p>
  </div>
  <div class="card">
    {#each rows as { label, changes } (label)}
      <div>
        <h3>{label}</h3>
        <p>
          {#each changes as { value, added, removed }, i (i)}
            {#if added}<ins>{value}</ins>{:else if removed}<del>{value}</del>{:else}{value}{/if}
          {/each}
        </p>
      </div>
    {/each}
  </div>
  {#each answered as { label, photos } (label)}
    <div>
      <p class="sub">‘{label}’으로 답한 사진 {photoCount(photos.length)}</p>
      <div class="photos">
        {#each photos as photo (photo)}<img src={pictureUrl("tile", photo)} alt="" />{/each}
      </div>
    </div>
  {/each}
  <div class="buttons">
    <Button
      variant="primary"
      size="l"
      busy={maker.busy && "준비하는 중"}
      disabled={trial.running}
      onclick={() => maker.revision && maker.tryIt(maker.revision)}
    >
      고친 기준으로 다시 시험
    </Button>
    <Button size="l" onclick={() => maker.editRevision()}>직접 고치기</Button>
    <Button size="l" variant="ghost" onclick={() => maker.finish()}>지금 기준 그대로</Button>
  </div>
  <p class="meta">시험 결과를 확인하기 전에는 다른 사진에 태그가 달리지 않아요</p>
{/if}

<style>
  .title {
    display: grid;
    gap: var(--sp-2);
  }

  .card {
    display: grid;
    gap: var(--sp-4);
    padding: var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-l);
  }

  h3 {
    color: var(--text-2);
    font-size: var(--fs-14);
    font-weight: var(--fw-medium);
  }

  .card p {
    font-size: var(--fs-16);
    line-height: 1.625rem;
    white-space: pre-wrap;
  }

  del {
    color: var(--danger);
  }

  ins {
    color: var(--accent);
    font-weight: var(--fw-strong);
    text-underline-offset: 3px;
  }

  .photos {
    display: flex;
    flex-wrap: wrap;
    gap: var(--photo-gap);
    margin-top: var(--sp-2);
  }

  img {
    width: 128px;
    height: 96px;
    border-radius: var(--r-photo);
    background: var(--surface-1);
    object-fit: cover;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
</style>
