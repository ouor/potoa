<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import SquareCheck from "@lucide/svelte/icons/square-check";
  import {
    commands,
    pictureUrl,
    unwrap,
    type PhotoId,
    type ReviewGroup,
    type ReviewList,
    type TagId,
    type ValueId,
  } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { followLibrary, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { reviewQuestion } from "$lib/app/review-words";
  import { count, findValue, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Tabs from "$lib/ui/Tabs.svelte";
  import { tick } from "svelte";
  import { byTag } from "./groups";

  type Props = {
    list: ReviewList;
    from: ValueId | null;
    onstart: (groups: ReviewGroup[]) => void;
  };
  let { list = $bindable(), from, onstart }: Props = $props();

  let groups = $state.raw<ReviewGroup[] | null>(null);
  let failure = $state.raw<unknown>(null);
  let showsRest = $state(false);
  let page = $state<HTMLElement | null>(null);
  let focused = false;

  async function load(isCurrent = () => true) {
    try {
      const all = await unwrap(commands.listReviewGroups());
      if (!isCurrent()) return;
      groups = all;
      failure = null;
    } catch (error) {
      if (isCurrent()) failure = error;
    }
    if (focused || !groups?.length) return;
    // The first question has the focus, so that Enter starts it.
    focused = true;
    await tick();
    const rows = [...(page?.querySelectorAll<HTMLElement>("[data-question]") ?? [])];
    (rows.find((row) => row.dataset.question === `${from}`) ?? rows[0])?.focus();
  }
  followLibrary(load);

  const inList = (name: ReviewList) => groups?.filter((group) => group.list === name) ?? [];
  const sum = (some: ReviewGroup[]) => some.reduce((total, group) => total + group.photos, 0);
  const tagOf = (id: TagId) => library.tag(id);
  const tags = $derived(byTag(inList(list), tagOf));
  const rest = $derived(inList("notWorthReviewing"));
  const amount = (value: number) => (value > 0 ? count(value) : undefined);

  const running = $derived(
    library.jobs?.jobs.some((job) => job.kind === "tags" || job.kind === "trial") ?? false,
  );
  const analyzed = $derived(
    library.tags.some(({ counts }) => counts.auto + counts.confirmed + counts.unsure > 0),
  );
  const empty = $derived(
    list === "held"
      ? { title: "보류한 사진이 없어요", text: "고르기 어려운 사진을 보류하면 여기에 모여요" }
      : !analyzed
        ? { title: "아직 분석한 사진이 없어요", text: "분석하면 확인할 사진이 여기 모여요" }
        : running
          ? { title: "아직 확인할 사진이 없어요", text: "분석 중이라 더 생길 수 있어요" }
          : { title: "확인할 사진이 없어요", text: "모두 끝났어요" },
  );
</script>

{#snippet pictures(photos: PhotoId[])}
  <span class="pictures">
    {#each photos as photo (photo)}
      <img src={pictureUrl("tile", photo)} alt="" />
    {/each}
  </span>
{/snippet}

{#snippet questions(some: { tag: TagId; groups: ReviewGroup[] }[])}
  {#each some as { tag: id, groups: values } (id)}
    {const tag = $derived(library.tag(id))}
    {#if tag}
      <section>
        <h3>{tag.name} <span class="meta">{photoCount(sum(values))}</span></h3>
        {#each values as group (group.value)}
          {const value = $derived(findValue(tag, group.value))}
          {#if value}
            <button
              type="button"
              class="row"
              data-question={group.value}
              onclick={() => onstart([group])}
            >
              <b>{reviewQuestion(tag, value)}</b>
              {@render pictures(group.preview)}
              <span class="sub left">{photoCount(group.photos)} 남음</span>
              <ChevronRight size={18} strokeWidth={1.75} />
            </button>
          {/if}
        {/each}
      </section>
    {/if}
  {/each}
{/snippet}

<div class="screen" bind:this={page}>
  <header>
    <h1>검토함</h1>
    <p class="sub">AI가 확신하지 못한 사진이에요. 안 봐도 검색과 저장은 할 수 있어요</p>
  </header>
  <Tabs
    label="확인할 사진"
    tabs={[
      { value: "unsure", label: "애매한 사진", count: amount(sum(inList("unsure"))) },
      {
        value: "sample",
        label: "자동으로 단 것 확인",
        count: amount(byTag(inList("sample"), tagOf).length),
      },
      { value: "held", label: "보류", count: amount(sum(inList("held"))) },
    ]}
    value={list === "notWorthReviewing" ? "unsure" : list}
    onchange={(next) => (list = next)}
  >
    <div class="page">
      {#if failure}
        <EmptyState
          icon={SquareCheck}
          title="확인할 사진을 불러오지 못했어요"
          text={errorWords(failure).help}
        >
          {#snippet actions()}<Button onclick={() => load()}>다시 시도</Button>{/snippet}
        </EmptyState>
      {:else if groups}
        {#if library.error && library.tags.length === 0}
          <LoadProblem title="태그를 불러오지 못했어요" />
        {:else if tags.length === 0}
          <div class="empty"><EmptyState icon={SquareCheck} {...empty} /></div>
        {:else if list === "sample"}
          <p class="sub intro">
            태그마다 30장까지 무작위로 뽑았어요. 3장 이상 틀리면 고치는 방법을 알려 드려요
          </p>
          {#each tags as { tag: id, groups: values } (id)}
            {const tag = $derived(library.tag(id))}
            {#if tag}
              <button
                type="button"
                class="row"
                data-question={values[0]?.value}
                onclick={() => onstart(values)}
              >
                <b>{tag.name}</b>
                {@render pictures(values.flatMap((group) => group.preview).slice(0, 4))}
                <span class="sub left">{photoCount(sum(values))} 남음</span>
                <ChevronRight size={18} strokeWidth={1.75} />
              </button>
            {/if}
          {/each}
        {:else}
          {@render questions(tags)}
        {/if}
        {#if list === "unsure" && rest.length > 0 && library.tags.length > 0}
          <p class="meta rest">
            ‘해당 없음’이나 ‘모르겠음’으로 보이는 {photoCount(sum(rest))}은 세지 않았어요. 확인하지
            않아도 괜찮아요
            <LinkButton aria-expanded={showsRest} onclick={() => (showsRest = !showsRest)}>
              {showsRest ? "접기" : "열어 보기"}
            </LinkButton>
          </p>
          {#if showsRest}{@render questions(byTag(rest, tagOf))}{/if}
        {/if}
      {/if}
    </div>
  </Tabs>
</div>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    padding: var(--sp-6) var(--page-x) var(--sp-4);
  }

  .page {
    display: flex;
    flex-direction: column;
    min-height: 100%;
    padding: var(--sp-4) var(--page-x) var(--sp-6);
  }

  .empty {
    display: grid;
    flex: 1;
  }

  .intro {
    padding-bottom: var(--sp-3);
  }

  section {
    padding-bottom: var(--sp-4);
  }

  h3 {
    padding: var(--sp-1) 0;
  }

  h3 .meta {
    font-weight: var(--fw-normal);
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 108px 18px;
    align-items: center;
    gap: 20px;
    width: calc(100% + 24px);
    margin: 0 -12px;
    padding: 12px;
    border: 0;
    border-radius: var(--r-m);
    background: none;
    text-align: left;
  }

  .row:is(:hover, :focus-visible) {
    background: var(--surface-1);
  }

  .row:focus-visible {
    outline-offset: -2px;
  }

  .row b {
    font-size: var(--fs-16);
  }

  .pictures {
    display: flex;
    gap: var(--sp-1);
  }

  .pictures img {
    width: 72px;
    height: 54px;
    border-radius: var(--r-photo);
    background: var(--surface-2);
    object-fit: cover;
  }

  .left {
    text-align: right;
  }

  .rest {
    padding: var(--sp-4) 0 var(--sp-2);
  }

  .rest :global(button) {
    font-size: inherit;
  }
</style>
