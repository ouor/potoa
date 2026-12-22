<script lang="ts">
  import FilePen from "@lucide/svelte/icons/file-pen";
  import {
    CommandError,
    commands,
    type KeywordCount,
    type SaveOptions,
    type SavePreview,
    type SaveTarget,
  } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { attempt, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { conditionsText } from "$lib/app/query";
  import { reasonCounts } from "$lib/app/save-words";
  import { saves } from "$lib/app/saves.svelte";
  import { search } from "$lib/app/search.svelte";
  import { say, sayError } from "$lib/app/toasts.svelte";
  import { count, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import RadioCards from "$lib/ui/RadioCards.svelte";

  import { tick, untrack, type Snippet } from "svelte";

  // What to save

  type Choice = SaveTarget["type"];
  const asked = navigation.saveTarget;
  navigation.saveTarget = null;
  if (asked?.type === "photos") saves.photos = asked.photos;

  // Coming from the menu nothing is chosen: this changes files (SAVE-15).
  let choice = $state<Choice | null>(asked?.type ?? null);
  // Names always start turned off: they go wherever the photo goes (SAVE-7).
  let options = $state.raw<SaveOptions>({
    humanOnly: false,
    googleDescription: false,
    includePeople: false,
  });
  const target: SaveTarget | null = $derived.by(() => {
    if (choice === null) return null;
    if (choice === "photos") return { type: "photos", photos: saves.photos };
    if (choice === "search") return { type: "search", query: search.query };
    return { type: "allChanges" };
  });

  let preview = $state.raw<SavePreview | null>(null);
  let failure = $state.raw<unknown>(null);
  let counting = $state(false);
  /** Photos that would change if all were saved, once known. */
  let all = $state<number | null>(null);
  let request = 0;

  async function load() {
    const mine = ++request;
    const [wanted, some] = [target, options];
    if (!wanted) return null;
    counting = true;
    const answer = await commands.previewSave(wanted, some);
    if (mine !== request) return null;
    counting = false;
    if (answer.status === "error") {
      failure = new CommandError(answer.error);
      return null;
    }
    failure = null;
    preview = answer.data;
    if (wanted.type === "allChanges") all = preview.photos;
    return preview;
  }
  /** The last count that was started. */
  let loading: ReturnType<typeof load> = Promise.resolve(null);
  $effect(() => {
    void [target, options];
    untrack(() => (loading = load()));
  });
  // Taking back a change of the user here changes what is saved. An analysis that adds tags
  // meanwhile does not: counting reads all files.
  const mounted = library.change;
  $effect(() => {
    if (library.change !== mounted && library.change.own) untrack(() => (loading = load()));
  });

  const found = $derived(search.active ? (search.result?.photos.length ?? 0) : 0);
  const choices = $derived([
    {
      value: "allChanges" as const,
      label: "바뀐 사진 전체",
      help: all === null ? "아직 파일에 적지 않은 태그가 있는 사진" : photoCount(all),
    },
    {
      value: "search" as const,
      label: "지금 검색 결과",
      help: search.active
        ? `${conditionsText(search.conditions)}, ${photoCount(found)}`
        : "사진 화면에서 먼저 검색해 주세요",
      disabled: !search.active,
    },
    {
      value: "photos" as const,
      label: "고른 사진",
      help:
        saves.photos.length > 0
          ? photoCount(saves.photos.length)
          : "사진 화면에서 먼저 골라 주세요",
      disabled: saves.photos.length === 0,
    },
  ]);

  // What would change

  let names = $state.raw<ReadonlySet<string>>(new Set());
  $effect(() => {
    if (!options.includePeople) return;
    void attempt(commands.getPeople()).then((people) => {
      if (people) names = new Set(people.people.map(({ name }) => name));
    });
  });
  const isName = ({ keyword }: KeywordCount) => options.includePeople && names.has(keyword);
  const added = $derived(preview?.added.filter((word) => !isName(word)) ?? []);
  const addedNames = $derived(preview?.added.filter(isName) ?? []);
  const nothing = $derived(preview?.files === 0);

  const SHOWN = 8;
  let showsAll = $state(false);
  const visible = $derived(added.length <= SHOWN || showsAll ? added : added.slice(0, SHOWN - 1));

  /** Said beside what stays, before anything is counted. */
  const changes = $derived(
    ["태그", options.googleDescription && "설명", options.includePeople && "사람 이름"]
      .filter(Boolean)
      .join(", "),
  );

  // Saving

  let starting = $state(false);
  let asksForNames = $state(false);
  let withoutNames = $state<HTMLElement | null>(null);

  const save = () => (addedNames.length > 0 ? (asksForNames = true) : void start());

  async function start(shown = preview) {
    if (!shown) return;
    starting = true;
    const error = await saves.begin("save", null, commands.startSave(shown.id));
    starting = false;
    if (!error) {
      if (choice === "photos") saves.photos = [];
      return;
    }
    if (error.code !== "stale") return sayError(new CommandError(error));
    await load();
    say("그사이 바뀐 것이 있어 다시 셌어요. 확인하고 다시 눌러 주세요");
  }

  async function startWithoutNames() {
    asksForNames = false;
    starting = true;
    const before = preview;
    options = { ...options, includePeople: false };
    await tick();
    const next = await loading;
    starting = false;
    if (!next) return;
    const words = (some: KeywordCount[] = []) => JSON.stringify(some);
    // Names saved before would be taken out now, which the user has not seen yet.
    if (next.files === 0 || words(next.removed) !== words(before?.removed))
      return say("이름을 뺀 결과예요. 확인하고 다시 눌러 주세요");
    await start(next);
  }

  /** ", 대신 바다 12개, 식당 2개" */
  const instead = (words: KeywordCount[]) =>
    words.length === 0
      ? ""
      : `, 대신 ${words.map(({ keyword, files }) => `${keyword} ${count(files)}개`).join(", ")}`;

  const nameList = $derived(
    addedNames.length > 3
      ? `${addedNames
          .slice(0, 3)
          .map(({ keyword }) => keyword)
          .join(", ")} 등 이름 ${count(addedNames.length)}개`
      : addedNames.map(({ keyword }) => keyword).join(", "),
  );
  const leftOut = $derived(
    preview
      ? [
          {
            what: "확인할 태그",
            tags: preview.toReview,
            photos: preview.unsure,
            why: "확인하면 쓸 수 있어요",
            go: () => navigation.open("review"),
          },
          {
            what: "분석 전인 태그",
            photos: preview.notAnalyzed,
            why: "분석이 끝나면 쓸 수 있어요",
          },
          { what: "직접 정한 날짜", photos: preview.humanDates, why: "앱 안에만 있어요" },
        ].filter(({ photos }) => photos > 0)
      : [],
  );
</script>

{#snippet more()}
  <li>
    <LinkButton aria-expanded={showsAll} onclick={() => (showsAll = !showsAll)}>
      {showsAll ? "접기" : `${count(added.length - visible.length)}개 더 보기`}
    </LinkButton>
  </li>
{/snippet}

{#snippet words(some: KeywordCount[], last?: Snippet)}
  <ul class="words">
    {#each some as { keyword, files } (keyword)}
      <li><span class="ellipsis" title={keyword}>{keyword}</span><span>{count(files)}</span></li>
    {/each}
    {@render last?.()}
  </ul>
{/snippet}

<div class="screen">
  <div class="page">
    <div class="promise">
      <section>
        <h3>바뀌는 것</h3>
        <p>사진 정보의 {changes}</p>
      </section>
      <section>
        <h3>그대로인 것</h3>
        <p>그림과 화질, 촬영일, 위치, 파일 날짜, 원래 있던 태그</p>
        {#if preview?.sidecars}
          <p class="meta">RAW 원본은 그대로 두고 옆에 .xmp 파일로 써요</p>
        {/if}
      </section>
    </div>
    <div class="choose">
      <section>
        <h3>어떤 사진에 쓸까요?</h3>
        <RadioCards
          label="어떤 사진에 쓸까요?"
          options={choices}
          value={choice}
          onchange={(next) => (choice = next)}
        />
      </section>
      <section>
        <h3>선택 사항</h3>
        <Checkbox
          checked={options.humanOnly}
          onchange={(humanOnly) => (options = { ...options, humanOnly })}
          help="AI가 자동으로 단 태그는 빼요"
        >
          <b>내가 확인한 태그만 쓰기</b>
        </Checkbox>
        <Checkbox
          checked={options.includePeople}
          onchange={(includePeople) => (options = { ...options, includePeople })}
          help="사진을 공유하면 이름도 함께 나가요"
        >
          <b>사람 이름도 쓰기</b>
        </Checkbox>
        <Checkbox
          checked={options.googleDescription}
          onchange={(googleDescription) => (options = { ...options, googleDescription })}
          help="설명 뒤에 #바다처럼 붙여요. Google 포토에서 검색되는지는 아직 확인하지 못했고, 이미 올린 사진을 다시 올리면 두 장이 될 수 있어요"
        >
          <b>Google 포토용 설명에도 추가</b>
        </Checkbox>
      </section>
    </div>

    <div class={["result", { counting }]} aria-busy={counting}>
      {#if failure}
        <EmptyState
          icon={FilePen}
          title="무엇이 바뀌는지 세지 못했어요"
          text={errorWords(failure).title}
        >
          {#snippet actions()}<Button onclick={load}>다시 시도</Button>{/snippet}
        </EmptyState>
      {:else if choice === null}
        <EmptyState
          icon={FilePen}
          title="아직 고른 사진이 없어요"
          text="어떤 사진에 쓸지 고르면 무엇이 바뀌는지 먼저 보여 드려요"
        />
      {:else if !preview}
        <div>
          <p class="big">바뀔 파일을 세고 있어요</p>
          <p class="sub">아직 아무 파일도 바꾸지 않았어요</p>
        </div>
      {:else}
        <div>
          {#if nothing}
            <p class="big">지금은 쓸 게 없어요</p>
            <p class="sub">
              {preview.blocked.length > 0
                ? "쓸 수 있는 파일에는 확실한 태그가 모두 적혀 있어요"
                : "확실한 태그는 모두 파일에 적혀 있어요"}
            </p>
          {:else}
            <p class="big">
              사진 {photoCount(preview.photos)}, 파일 {count(preview.files)}개가 바뀌어요
            </p>
            {#if preview.files > preview.photos}
              <p class="sub">같은 사진의 복사본 파일에도 함께 써요</p>
            {/if}
          {/if}
        </div>

        {#if !nothing}
          <section>
            <h3>추가할 태그 <span class="meta">파일 수</span></h3>
            {#if added.length > 0}
              {@render words(visible, added.length > SHOWN ? more : undefined)}
            {:else}<p class="sub">없어요</p>{/if}
          </section>
          {#if addedNames.length > 0}
            <section>
              <h3>추가할 사람 이름 <span class="meta">파일 수</span></h3>
              {@render words(addedNames)}
            </section>
          {/if}
        {/if}

        <div class="pair">
          {#if !nothing}
            <section>
              <h3>뺄 태그</h3>
              {#if preview.removed.length > 0}
                <ul>
                  {#each preview.removed as { keyword, files, replacedBy } (keyword)}
                    <li>
                      {keyword} <span class="sub">{count(files)}개{instead(replacedBy)}</span>
                    </li>
                  {/each}
                </ul>
                <p class="sub">전에 이 앱이 적었지만 이제 맞지 않아요</p>
              {:else}<p class="sub">없어요</p>{/if}
            </section>
          {/if}
          <section>
            <h3>쓰지 못할 파일</h3>
            {#if preview.blocked.length > 0}
              <p>
                {count(preview.blocked.length)}개
                <span class="sub">{reasonCounts(preview.blocked)}</span>
              </p>
              <FileList files={preview.blocked} title="쓰지 못할 파일" first={0} />
            {:else}<p class="sub">없어요</p>{/if}
          </section>
        </div>

        {#if leftOut.length > 0}
          <section>
            <h3>쓰지 않는 것</h3>
            <ul class="left-out">
              {#each leftOut as { what, tags, photos, why, go } (what)}
                <li>
                  {#if tags}
                    사진 {photoCount(photos)}의 확인할 태그 {count(tags)}개
                    <span class="sub">{why}</span>
                  {:else}
                    {what} <span class="sub">사진 {photoCount(photos)}, {why}</span>
                  {/if}
                  {#if go}<LinkButton onclick={go}>검토하러 가기</LinkButton>{/if}
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      {/if}
    </div>
  </div>

  <footer>
    <FilePen size={18} strokeWidth={1.75} />
    <div class="what">
      {#if nothing || !preview}
        <b>아직 바뀌는 파일이 없어요</b>
        <p class="meta">버튼을 누르기 전에는 원본 파일을 바꾸지 않아요</p>
      {:else}
        <b>원본 파일 {count(preview.files)}개가 바뀌어요</b>
        <p class="meta">쓴 기록에서 쓰기 전으로 되돌릴 수 있어요</p>
      {/if}
    </div>
    <Button
      variant="write"
      size="l"
      icon={FilePen}
      disabled={counting || !preview || nothing || !!failure}
      busy={starting && "준비하는 중"}
      onclick={save}
    >
      사진 파일에 태그 쓰기
    </Button>
  </footer>
</div>

<Dialog
  open={asksForNames}
  onclose={() => (asksForNames = false)}
  title="사람 이름도 파일에 적을까요?"
  focus={() => withoutNames}
>
  <p>
    {nameList}{addedNames.length > 3 ? "가" : " 이름이"} 사진 파일에 들어가요. 이 사진을 다른 사람에게
    보내면 이름도 함께 나가요
  </p>
  {#snippet actions()}
    <span class="cancel">
      <Button variant="ghost" onclick={() => (asksForNames = false)}>취소</Button>
    </span>
    <Button bind:ref={withoutNames} onclick={startWithoutNames}>이름 빼고 쓰기</Button>
    <Button
      variant="write"
      onclick={() => {
        asksForNames = false;
        void start();
      }}
    >
      이름까지 쓰기
    </Button>
  {/snippet}
</Dialog>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .page {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(300px, 380px) minmax(0, 1fr);
    align-items: start;
    gap: var(--sp-10);
    min-height: 0;
    max-width: 1280px;
    overflow: auto;
    padding: var(--sp-6) var(--page-x);
  }

  .promise {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    padding-bottom: var(--sp-6);
    border-bottom: 1px solid var(--line);
  }

  .choose,
  .result {
    display: grid;
    gap: var(--sp-6);
  }

  .result {
    transition: opacity var(--t-base) var(--ease);
  }

  .counting {
    opacity: 0.5;
  }

  .choose section {
    display: grid;
    justify-items: start;
    gap: var(--sp-2);
  }

  .choose section > :global(.radio-cards) {
    width: 100%;
  }

  .big {
    font-size: var(--fs-26);
    line-height: var(--lh-26);
    font-weight: var(--fw-strong);
  }

  h3 .meta {
    font-weight: var(--fw-normal);
  }

  .words {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: var(--sp-8);
  }

  .words li {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-4);
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--line);
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-8);
  }

  .left-out li {
    padding: 2px 0;
  }

  footer {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--page-x);
    border-top: 1px solid var(--line);
  }

  footer .what {
    flex: 1;
  }

  .cancel {
    margin-right: auto;
  }

  @media (max-width: 1159px) {
    .page {
      grid-template-columns: 300px minmax(0, 1fr);
      gap: var(--sp-8);
    }
  }
</style>
