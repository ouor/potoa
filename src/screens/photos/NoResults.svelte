<script lang="ts">
  import Calendar from "@lucide/svelte/icons/calendar";
  import { commands, type Condition, type Relaxation, type SearchQuery } from "$lib/api";
  import { library } from "$lib/app/library.svelte";
  import { conditionsOf, conditionsText, dateLabel, emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";

  let relaxations = $state.raw<Relaxation[]>([]);
  const query = $derived(search.shown);
  const result = $derived(search.result);

  $effect(() => {
    let current = true;
    void commands.relaxQuery(query).then((answer) => {
      if (current && answer.status === "ok") relaxations = answer.data;
    });
    return () => (current = false);
  });

  /** The part of the query one entry takes away, and the rest. */
  function split(condition: Condition): { part: SearchQuery; rest: SearchQuery } {
    switch (condition.type) {
      case "person":
        return {
          part: { ...emptyQuery, people: [condition.id] },
          rest: { ...query, people: query.people.filter((id) => id !== condition.id) },
        };
      case "tag":
        return {
          part: { ...emptyQuery, values: query.values.filter((v) => v.tag === condition.id) },
          rest: { ...query, values: query.values.filter((v) => v.tag !== condition.id) },
        };
      case "dates":
        return {
          part: { ...emptyQuery, dates: query.dates },
          rest: { ...query, dates: [], dateSources: [] },
        };
      case "places":
        return { part: { ...emptyQuery, places: query.places }, rest: { ...query, places: [] } };
      case "accounts":
        return {
          part: { ...emptyQuery, accounts: query.accounts },
          rest: { ...query, accounts: [] },
        };
    }
  }

  const words = (part: SearchQuery) => conditionsText(conditionsOf(part, library.tags, search));
  const dates = $derived(query.dates.map(dateLabel).join(" 또는 "));
</script>

<div class="none">
  <div>
    <h2>조건에 모두 맞는 사진이 없어요</h2>
    {#if relaxations.length > 1}<p class="sub">조건을 하나 빼면 이만큼 나와요</p>{/if}
  </div>
  {#if relaxations.length > 1}
    <ul>
      {#each relaxations as { without, photos } (JSON.stringify(without))}
        {const parts = $derived(split(without))}
        <li>
          <span class="part"><b>{words(parts.part)}</b> 빼기</span>
          <span class="sub">{photoCount(photos)}</span>
          {#if photos > 0}
            <Button size="s" onclick={() => search.open(parts.rest)}>빼고 보기</Button>
          {:else}
            <span class="blank"></span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if result?.unsureCount}
    <Notice
      tone="unsure"
      title="애매한 사진은 {photoCount(result.unsureCount)} 있어요"
      text="맞는지 확신하지 못한 사진이에요"
    >
      {#snippet actions()}
        <Button onclick={() => search.open({ ...query, unsure: "include" })}>
          애매한 사진 보기
        </Button>
      {/snippet}
    </Notice>
  {/if}
  {#if result?.undated}
    {const rest = $derived(split({ type: "dates" }).rest)}
    <Notice
      icon={Calendar}
      title="날짜 모르는 {words(rest)} 사진이 {photoCount(result.undated)} 있어요"
      text="{dates} 사진이 섞여 있다면 날짜를 정해 주세요"
    >
      {#snippet actions()}
        <Button onclick={() => search.open({ ...rest, dates: [{ type: "unknown" }] })}>
          날짜 정하러 가기
        </Button>
      {/snippet}
    </Notice>
  {/if}
  {#if result?.notAnalyzed}
    <p class="meta">
      {dates ? `${dates} 사진 중 ` : ""}{josa(photoCount(result.notAnalyzed), "은/는")} 아직 분석 전이에요
    </p>
  {/if}
</div>

<style>
  .none {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    max-width: 688px;
    padding: var(--sp-6);
  }

  .sub {
    margin-top: var(--sp-1);
  }

  ul {
    border-block: 1px solid var(--line);
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    min-height: 52px;
  }

  li + li {
    border-top: 1px solid var(--line);
  }

  li .sub {
    margin: 0;
  }

  .part {
    flex: 1;
  }

  .blank {
    width: 72px;
  }
</style>
