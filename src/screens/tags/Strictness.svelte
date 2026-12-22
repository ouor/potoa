<script lang="ts">
  import {
    commands,
    type Strictness,
    type StrictnessPreview,
    type Tag,
    type TagId,
  } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { attempt } from "$lib/app/library.svelte";
  import { count, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Segmented from "$lib/ui/Segmented.svelte";

  /** How sure is sure enough. Shows what would change before it does (TAG-3). */
  let { tag }: { tag: Tag } = $props();

  const LEVELS: { value: Strictness; label: string }[] = [
    { value: "strict", label: "꼼꼼히" },
    { value: "normal", label: "보통" },
    { value: "loose", label: "넉넉히" },
  ];
  const nameOf = (level: Strictness) => LEVELS.find(({ value }) => value === level)?.label ?? "";

  type Look = { of: TagId; level: Strictness; preview: StrictnessPreview };
  let looked = $state.raw<Look | null>(null);
  const shown = $derived(
    looked && looked.of === tag.id && looked.level !== tag.strictness ? looked : null,
  );
  let request = 0;
  let busy = $state(false);

  async function look(level: Strictness) {
    const { id } = tag;
    const mine = ++request;
    if (level === tag.strictness) return (looked = null);
    const preview = await attempt(commands.previewStrictness(id, level));
    if (preview && mine === request) looked = { of: id, level, preview };
  }

  async function use(level: Strictness) {
    const { id, name } = tag;
    busy = true;
    const done = await change(
      commands.setStrictness(id, level),
      () => `${josa(name, "을/를")} ‘${nameOf(level)}’로 바꿨어요`,
    );
    busy = false;
    if (done) looked = null;
  }

  const EXPLAINED: Record<Strictness, string> = {
    strict: "아주 확실할 때만 자동으로 달아요. 직접 볼 사진이 늘어요",
    normal: "꽤 확실하면 자동으로 달아요",
    loose: "조금 덜 확실해도 자동으로 달아요. 틀린 태그가 늘 수 있어요",
  };
</script>

<section aria-label="얼마나 확실해야 자동으로 달까요?">
  <h3>얼마나 확실해야 자동으로 달까요?</h3>
  <Segmented
    label="얼마나 확실해야 자동으로 달까요?"
    options={LEVELS}
    value={shown?.level ?? tag.strictness}
    onchange={look}
  />
  <p class="meta">{EXPLAINED[shown?.level ?? tag.strictness]}</p>
  {#if shown}
    {const { now, then } = $derived(shown.preview)}
    {const known = $derived(then.auto + then.unsure > 0)}
    <div class="preview" role="status">
      {#if known}
        <div class="mix" aria-hidden="true">
          <span class="auto" style:flex-grow={then.auto}></span>
          <span class="unsure-part" style:flex-grow={then.unsure}></span>
        </div>
        <div class="counts">
          <span>자동 <s class="sub">{count(now.auto)}</s> <b>{photoCount(then.auto)}</b></span>
          <span class="unsure">
            애매 <s>{count(now.unsure)}</s> <b>{photoCount(then.unsure)}</b>
          </span>
        </div>
        <p class="meta">
          {#if then.toReview === now.toReview}
            직접 볼 사진은 {photoCount(now.toReview)} 그대로예요
          {:else}
            직접 볼 사진이 {photoCount(now.toReview)}에서 {photoCount(then.toReview)}으로 {then.toReview >
            now.toReview
              ? "늘어요"
              : "줄어요"}
          {/if}
        </p>
      {:else}
        <p class="meta">아직 분석한 사진이 없어서 분석할 때부터 적용돼요</p>
      {/if}
      <div class="line">
        <Button
          size="s"
          variant="primary"
          busy={busy && "바꾸는 중"}
          onclick={() => use(shown.level)}
        >
          {nameOf(shown.level)}로 바꾸기
        </Button>
        <Button size="s" variant="ghost" onclick={() => (looked = null)}>그대로 두기</Button>
      </div>
    </div>
  {/if}
</section>

<style>
  section {
    display: grid;
    justify-items: start;
    gap: var(--sp-2);
  }

  h3 {
    font-size: var(--fs-14);
    line-height: var(--lh-14);
  }

  .preview {
    display: grid;
    gap: var(--sp-2);
    justify-self: stretch;
    padding: 14px var(--sp-4);
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .mix {
    display: flex;
    gap: 2px;
    height: 10px;
  }

  .mix > span {
    flex-basis: 0;
    min-width: 2px;
    border-radius: 2px;
  }

  .auto {
    background: var(--accent);
  }

  /* Striped, so that it differs without color too. */
  .unsure-part {
    border: 1px solid var(--unsure);
    background: repeating-linear-gradient(135deg, var(--unsure) 0 3px, transparent 3px 6px);
  }

  .counts {
    display: flex;
    justify-content: space-between;
  }

  .unsure {
    color: var(--unsure);
  }

  .line {
    display: flex;
    gap: var(--sp-2);
  }
</style>
