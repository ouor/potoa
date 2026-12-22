<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Users from "@lucide/svelte/icons/users";
  import {
    commands,
    unwrap,
    type ClusterCard,
    type Group,
    type PeopleOverview,
    type PersonId,
  } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { isTyping } from "$lib/app/keys";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { count, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import SelectionBar from "$lib/ui/SelectionBar.svelte";
  import { tick } from "svelte";
  import { groupKey } from "./groups";
  import MergeDialog, { type MergeSide } from "./MergeDialog.svelte";
  import NameField from "./NameField.svelte";
  import PairQuestion from "./PairQuestion.svelte";

  let { from, onopen }: { from: Group | null; onopen: (group: Group) => void } = $props();

  const FIRST = 6;
  const MORE = 24;

  let overview = $state.raw<PeopleOverview | null>(null);
  let failure = $state.raw<unknown>(null);
  let limit = $state(FIRST);
  let showsHidden = $state(false);
  let hiddenLimit = $state(MORE);
  let page = $state<HTMLElement | null>(null);

  async function load(isCurrent = () => true) {
    try {
      const first = overview === null;
      const people = await unwrap(commands.getPeople());
      if (!isCurrent()) return;
      overview = people;
      failure = null;
      if (!first || !from) return;
      await tick();
      page?.querySelector<HTMLElement>(`[data-group="${groupKey(from)}"]`)?.focus();
    } catch (error) {
      if (isCurrent()) failure = error;
    }
  }
  followLibrary(load);

  const people = $derived(overview?.people ?? []);
  const unnamed = $derived(overview?.unnamed ?? []);
  const hidden = $derived(overview?.hidden ?? []);
  const job = $derived(library.jobs?.jobs.find(({ kind }) => kind === "faces"));
  const nothing = $derived(people.length + unnamed.length + hidden.length === 0);

  async function startFaces() {
    if ((await attempt(commands.setFacesEnabled(true))) === undefined) return;
    void settings.load();
    await attempt(commands.startFaces());
  }

  // Choosing groups to merge

  let selecting = $state(false);
  let selected = $state.raw<ReadonlySet<string>>(new Set());
  let merging = $state.raw<MergeSide[] | null>(null);
  /** The field with a taken name, to go back to. */
  let asking = $state.raw<HTMLElement | null>(null);

  const sides = $derived(
    new Map<string, MergeSide>([
      ...people.map(({ id, name, photos, cover }): [string, MergeSide] => {
        const group: Group = { type: "person", id };
        return [groupKey(group), { group, name, photos, cover }];
      }),
      ...[...unnamed, ...hidden].map(({ id, photos, cover }): [string, MergeSide] => {
        const group: Group = { type: "cluster", id };
        return [groupKey(group), { group, name: null, photos, cover }];
      }),
    ]),
  );
  const chosen = $derived([...selected].flatMap((key) => sides.get(key) ?? []));

  function press(group: Group) {
    if (!selecting) return onopen(group);
    const next = new Set(selected);
    if (!next.delete(groupKey(group))) next.add(groupKey(group));
    selected = next;
  }
  function stop() {
    selecting = false;
    selected = new Set();
  }

  function askTaken(cluster: ClusterCard, person: PersonId, field: HTMLElement | null) {
    const owner = sides.get(`person:${person}`);
    const other = sides.get(`cluster:${cluster.id}`);
    if (!owner || !other) return;
    asking = field;
    merging = [owner, other];
  }

  /** The named group leaves the list, so the next field is looked up before that. */
  async function goOn(field: HTMLElement | null) {
    const fields = [...(page?.querySelectorAll<HTMLElement>("[data-name-field]") ?? [])];
    const next = field ? fields[fields.indexOf(field) + 1] : undefined;
    await tick();
    next?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !selecting || isTyping(event) || navigation.viewer) return;
    event.preventDefault();
    stop();
  }
</script>

<svelte:window onkeydown={keydown} />

{#snippet face(group: Group, cover: number | null | undefined, size: number, label: string)}
  {const key = $derived(groupKey(group))}
  <button
    type="button"
    class={["pick", { chosen: selected.has(key), round: size < 96 }]}
    data-group={key}
    aria-label={label}
    aria-pressed={selecting ? selected.has(key) : undefined}
    onclick={() => press(group)}
  >
    <FaceImage face={cover} {size} />
    {#if selecting}<span class="mark"><Check size={15} strokeWidth={3} /></span>{/if}
  </button>
{/snippet}

{#snippet clusters(cards: ClusterCard[])}
  <ul class="unnamed">
    {#each cards as cluster (cluster.id)}
      <li>
        {@render face(
          { type: "cluster", id: cluster.id },
          cluster.cover,
          64,
          `이름 없는 사람, 사진 ${photoCount(cluster.photos)}`,
        )}
        <NameField
          {cluster}
          {people}
          onnamed={(field) => void goOn(field)}
          ontaken={(person, field) => askTaken(cluster, person, field)}
        />
      </li>
    {/each}
  </ul>
{/snippet}

<div class="screen">
  <div class="page" bind:this={page}>
    <header>
      <div>
        <h1>인물</h1>
        {#if !nothing}<p class="sub">이름을 붙이면 그 사람 사진을 모두 찾을 수 있어요</p>{/if}
      </div>
      {#if people.length + unnamed.length > 1}
        <Button aria-pressed={selecting} onclick={() => (selecting ? stop() : (selecting = true))}>
          {selecting ? "그만 고르기" : "직접 골라 합치기"}
        </Button>
      {/if}
    </header>

    {#if failure}
      <div class="empty">
        <EmptyState icon={Users} title="인물을 불러오지 못했어요" text={errorWords(failure).help}>
          {#snippet actions()}<Button onclick={() => load()}>다시 시도</Button>{/snippet}
        </EmptyState>
      </div>
    {:else if overview && nothing}
      <div class="empty">
        {#if overview.stage === "off"}
          <EmptyState icon={Users} title="얼굴로 사람 묶기가 꺼져 있어요">
            {#snippet actions()}
              <Button onclick={() => navigation.open("settings")}>설정 열기</Button>
            {/snippet}
          </EmptyState>
        {:else if overview.stage === "notStarted"}
          <EmptyState
            icon={Users}
            title="사진을 아직 분석하지 않았어요"
            text="얼굴을 찾으면 같은 사람끼리 모아 드려요. 사진은 이 PC 밖으로 나가지 않아요"
          >
            {#snippet actions()}
              <Button variant="primary" onclick={startFaces}>얼굴 찾기 시작</Button>
            {/snippet}
          </EmptyState>
        {:else if overview.stage === "running"}
          <EmptyState
            icon={Users}
            title="얼굴을 찾고 있어요"
            text="{job
              ? `${photoCount(job.done)}까지 봤어요. `
              : ''}비슷한 얼굴이 모이는 대로 여기에 나타나요"
          />
        {:else}
          <EmptyState icon={Users} title="사진에서 얼굴을 찾지 못했어요" />
        {/if}
      </div>
    {:else if overview}
      {#if overview.questions > 0 && !selecting}
        <PairQuestion questions={overview.questions} />
      {/if}
      {#if unnamed.length > 0 || hidden.length > 0}
        <section>
          <div class="title">
            <h2>누구인가요?</h2>
            <span class="sub">이름 없는 사람 {count(unnamed.length)}명</span>
          </div>
          {@render clusters(unnamed.slice(0, limit))}
          <div class="more">
            {#if unnamed.length > limit}
              <Button size="s" onclick={() => (limit += MORE)}>
                {count(Math.min(MORE, unnamed.length - limit))}개 더 보기
              </Button>
            {/if}
            {#if hidden.length > 0}
              <Button
                size="s"
                variant="ghost"
                aria-expanded={showsHidden}
                onclick={() => (showsHidden = !showsHidden)}
              >
                몇 장만 나온 얼굴 {showsHidden ? "접기" : `${count(hidden.length)}개 보기`}
              </Button>
            {/if}
          </div>
          {#if showsHidden}
            {@render clusters(hidden.slice(0, hiddenLimit))}
            {#if hidden.length > hiddenLimit}
              <div class="more">
                <Button size="s" onclick={() => (hiddenLimit += MORE)}>
                  {count(Math.min(MORE, hidden.length - hiddenLimit))}개 더 보기
                </Button>
              </div>
            {/if}
          {/if}
        </section>
      {/if}
      {#if people.length > 0}
        <section>
          <div class="title">
            <h2>이름 붙인 사람</h2>
            <span class="sub">{count(people.length)}명</span>
          </div>
          <ul class="people">
            {#each people as person (person.id)}
              <li>
                {@render face(
                  { type: "person", id: person.id },
                  person.cover,
                  160,
                  `${person.name}, 사진 ${photoCount(person.photos)}`,
                )}
                <b class="ellipsis">{person.name}</b>
                <span class="meta">사진 {photoCount(person.photos)}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  </div>

  {#if selecting && chosen.length === 0}
    <p class="hint">합칠 얼굴을 두 개 이상 누르세요</p>
  {:else if selecting}
    <SelectionBar
      count={chosen.length}
      what="{count(chosen.length)}명"
      onclear={() => (selected = new Set())}
    >
      <Button variant="primary" disabled={chosen.length < 2} onclick={() => (merging = chosen)}>
        합치기
      </Button>
    </SelectionBar>
  {/if}
</div>

<MergeDialog
  sides={merging}
  cancel={asking ? "다른 이름 쓰기" : "취소"}
  oncancel={() => {
    merging = null;
    const field = asking;
    asking = null;
    setTimeout(() => field?.focus());
  }}
  onmerged={() => {
    void goOn(asking);
    merging = null;
    asking = null;
    stop();
  }}
/>

<style>
  .screen {
    position: relative;
    height: 100%;
  }

  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-8);
    height: 100%;
    overflow: auto;
    padding: var(--sp-6) var(--page-x) 96px;
  }

  header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: var(--sp-4);
    margin-bottom: calc(-1 * var(--sp-2));
  }

  .empty {
    display: grid;
    flex: 1;
  }

  section {
    display: grid;
    gap: var(--sp-4);
  }

  .title,
  .more {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }

  .unnamed {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: var(--sp-4) var(--sp-6);
  }

  .unnamed li {
    display: flex;
    align-items: start;
    gap: var(--sp-3);
    min-height: 64px;
  }

  .people {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(148px, 1fr));
    gap: 20px var(--sp-4);
  }

  .people li {
    display: grid;
  }

  .people .pick {
    margin-bottom: var(--sp-2);
  }

  .people .pick :global(.face) {
    width: 100% !important;
    height: auto !important;
    aspect-ratio: 1;
  }

  .pick {
    position: relative;
    display: block;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--r-m);
    background: none;
  }

  .pick.round {
    border-radius: 50%;
  }

  .pick.chosen {
    box-shadow: 0 0 0 3px var(--accent);
  }

  .mark {
    position: absolute;
    top: 6px;
    left: 6px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 1.5px solid var(--line-strong);
    border-radius: 50%;
    background: var(--raised);
    color: transparent;
  }

  .round .mark {
    top: -4px;
    left: -4px;
  }

  .chosen .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .hint {
    position: absolute;
    bottom: var(--sp-4);
    left: 50%;
    padding: 10px var(--sp-5);
    border-radius: var(--r-l);
    background: var(--raised);
    box-shadow: var(--shadow-2);
    translate: -50%;
  }
</style>
