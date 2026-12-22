<script lang="ts">
  import {
    commands,
    pictureUrl,
    type PhotoId,
    type Tag,
    type TrialPhoto,
    type TrialResult,
    type TrialTag,
    type ValueId,
  } from "$lib/api";
  import X from "@lucide/svelte/icons/x";
  import { changedQuietly } from "$lib/app/changes";
  import { attempt, followLibrary } from "$lib/app/library.svelte";
  import { count, findValue, josa, photoCount, takesText, valueName } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ReviewGrid from "$lib/ui/ReviewGrid.svelte";
  import Tabs from "$lib/ui/Tabs.svelte";
  import ValuePicker from "$lib/ui/ValuePicker.svelte";
  import Images from "@lucide/svelte/icons/images";
  import { tick } from "svelte";
  import CriteriaEditor from "./CriteriaEditor.svelte";
  import { choicesOf, MANY, unknownOf } from "./status";
  import { tagsView } from "./view.svelte";

  /** The photos of one tag in the trial, by the value the AI gave them. */
  type Props = {
    tag: Tag;
    result: Omit<TrialTag, "tag"> & { share: number };
    /** Seconds for the whole library, if the tag is asked by itself. */
    extra: number | null;
  };
  let { tag, result, extra }: Props = $props();

  /** The answers of now, and those the tabs were made of: photos stay while one corrects. */
  let now = $state.raw<TrialResult | null>(null);
  let shown = $state.raw<TrialPhoto[]>([]);
  let failed = $state(false);
  let request = 0;
  let latest: Promise<void> = Promise.resolve();
  /** Done when the newest answer is shown, whoever asked for it. */
  const load = () => (latest = read(++request));
  async function read(mine: number): Promise<void> {
    const answer = await commands.getTrialResult(tag.id);
    if (mine !== request) return latest;
    failed = answer.status === "error";
    if (answer.status === "error") return;
    now = answer.data;
    const photos = answer.data.photos;
    if (photos.length !== shown.length || photos.some(({ photo }, i) => photo !== shown[i]?.photo))
      shown = photos;
  }
  followLibrary(load, () => tag.id);

  // Tabs

  type Tab = { key: string; label: string; photos: TrialPhoto[] };
  const tabs = $derived.by(() => {
    const by = (label: string, key: string, belongs: (photo: TrialPhoto) => boolean): Tab => ({
      key,
      label,
      photos: shown.filter(belongs),
    });
    const isSure = ({ state }: TrialPhoto) => state === "auto" || state === "human";
    const rest = [
      by("안 본 사진 (스크린샷·문서)", "notApplicable", (photo) => photo.state === "notApplicable"),
      by("분석 실패", "failed", ({ state }) => state === "failed" || state === "notAnalyzed"),
    ];
    return [
      ...tag.values.map((value) =>
        by(value.label, `${value.id}`, (photo) => isSure(photo) && photo.value === value.id),
      ),
      by("애매", "unsure", (photo) => photo.state === "unsure"),
      ...rest.filter(({ photos }) => photos.length > 0),
    ];
  });
  let wanted = $state<string | null>(null);
  /** At first the first value that has photos. */
  const tab = $derived(
    tabs.find(({ key }) => key === wanted) ??
      tabs.find(({ photos }) => photos.length > 0) ??
      tabs[0],
  );

  const comparison = $derived(now?.comparison);
  let onlyChanged = $state(false);
  /** The answers of the user stay, so there is nothing to look at again. */
  const changed = $derived(
    new Set(
      shown.filter((each) => each.changed && each.state !== "human").map(({ photo }) => photo),
    ),
  );
  const photos = $derived(
    onlyChanged
      ? shown.filter(({ photo }) => changed.has(photo)).map(({ photo }) => photo)
      : (tab?.photos.map(({ photo }) => photo) ?? []),
  );

  const isUnsureTab = $derived(!onlyChanged && tab?.key === "unsure");
  /** Nothing to correct where the tag was not asked. */
  const fixed = $derived(tab?.key === "notApplicable" || tab?.key === "failed");
  const title = $derived.by(() => {
    if (onlyChanged) return `값이 바뀐 사진 ${photoCount(photos.length)}`;
    const number = photoCount(photos.length);
    if (tab?.key === "unsure") return `AI가 애매해한 사진 ${number}`;
    if (tab?.key === "notApplicable") return `스크린샷이나 문서라서 안 본 사진 ${number}`;
    if (tab?.key === "failed") return `분석하지 못한 사진 ${number}`;
    const value = tag.values.find(({ id }) => `${id}` === tab?.key);
    return value ? `${josa(valueName(tag, value), "으로/로")} 보이는 사진 ${number}` : number;
  });
  const hint = $derived.by(() => {
    if (onlyChanged && comparison && comparison.changed > photos.length)
      return "직접 답한 사진은 빼고 보여줘요";
    if (fixed) return "";
    if (isUnsureTab) return "누르면 맞는 값을 고를 수 있어요. 다 고르지 않아도 돼요";
    return tag.kind === "yesNo" ? "누르면 반대 값이 돼요" : "누르면 맞는 값을 고를 수 있어요";
  });

  // Correcting

  const current = $derived(new Map(now?.photos.map((photo) => [photo.photo, photo])));
  const first = $derived(new Map(shown.map((photo) => [photo.photo, photo])));
  /** The photo the row at the bottom is about. */
  let picking = $state<PhotoId | null>(null);
  /** Wrong, without a right value: the app keeps these for the review. */
  let held = $state.raw(new Set<PhotoId>());

  const labelOf = (value: ValueId | null | undefined) =>
    value == null ? "" : (findValue(tag, value)?.label ?? "");
  const marks = $derived.by(() => {
    const wrong = new Map<PhotoId, string>();
    const answered = new Map<PhotoId, string>();
    for (const photo of photos) {
      const answer = current.get(photo);
      const start = first.get(photo);
      if (held.has(photo)) wrong.set(photo, "모르겠음");
      else if (answer?.state === "human") {
        const isFix = start?.state !== "unsure" && start?.value !== answer.value;
        (isFix ? wrong : answered).set(photo, labelOf(answer.value));
      } else if (photo === picking && !isUnsureTab) wrong.set(photo, "값 고르기");
    }
    return { wrong, answered };
  });

  /** One after the other, so that a second click sees what the first one did. */
  let queue: Promise<void> = Promise.resolve();
  const inTurn = (work: () => Promise<void>) => (queue = queue.then(work));

  async function give(photo: PhotoId, value: ValueId | null) {
    if ((await attempt(commands.setTagValue([photo], tag.id, value))) === undefined) return;
    held = new Set([...held].filter((other) => other !== photo));
    changedQuietly();
    await load();
  }

  /** As it was when the screen was opened. */
  async function restore(photo: PhotoId) {
    const start = first.get(photo);
    await give(photo, start?.state === "human" ? (start.value ?? null) : null);
  }

  const toggle = (photo: PhotoId) => inTurn(() => mark(photo));
  async function mark(photo: PhotoId) {
    if (fixed) return;
    const answer = current.get(photo);
    const start = first.get(photo);
    const isGiven =
      held.has(photo) ||
      (answer?.state === "human" && (start?.state !== "human" || start.value !== answer.value));
    if (isGiven || photo === picking) {
      picking = null;
      if (isGiven) await restore(photo);
      return;
    }
    if (tag.kind === "yesNo" && start?.state !== "unsure") {
      const other = tag.values.find((value) => value.id !== answer?.value);
      if (other) await give(photo, other.id);
      return;
    }
    picking = photo;
    // The row of values takes some of the height.
    await tick();
    document.querySelector(`[data-photo="${photo}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function pick(value: ValueId | null) {
    const photo = picking;
    if (photo !== null) void inTurn(() => choose(photo, value));
  }
  async function choose(photo: PhotoId, value: ValueId | null) {
    const chosen = value ?? unknownOf(tag)?.id ?? null;
    if (chosen !== null) return give(photo, chosen);
    // It is wrong, but nobody knows what is right. An unsure photo just stays unsure.
    const start = first.get(photo);
    if (start && start.state !== "unsure" && start.value != null) {
      const question = { photo, guess: start.value };
      const outcome = commands.answerTagQuestion(tag.id, question, "wrong");
      if ((await attempt(outcome)) === undefined) return;
      held = new Set(held).add(photo);
      changedQuietly();
    }
    if (picking === photo) picking = null;
  }
  const picked = $derived.by(() => {
    const answer = picking === null ? undefined : current.get(picking);
    if (picking === null || answer?.state !== "human") return -1;
    return answer.value === unknownOf(tag)?.id ? null : (answer.value ?? -1);
  });

  /** Closes what is open here before the screen itself. */
  function escape(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (picking !== null) picking = null;
    else if (editing) closeEditor();
    else return;
    event.preventDefault();
  }

  function describe(photo: PhotoId, index: number) {
    const start = first.get(photo);
    const value = start?.state === "unsure" ? "애매" : labelOf(start?.value);
    return `${index + 1}번째 사진${value ? `, ${value}` : ""}`;
  }

  let editing = $state(false);
  const closeEditor = () => tagsView.leave(() => (editing = false));
  const none = $derived(tag.values.find((value) => value.role === "none"));
  const warning = $derived.by(() => {
    const parts: string[] = [];
    if (result.notWorthReviewing > 0)
      parts.push(
        `그중 ${none ? `‘${none.label}’${josa.pick(none.label, "으로/로")} 보이는 ` : "값이 없어 보이는 "}${photoCount(result.notWorthReviewing)}은 볼 필요가 없어요.`,
      );
    parts.push(
      tag.builtin
        ? `기준을 고치면 줄어들 수 있지만, 이 태그만 따로 분석하느라 전체에 적용할 때 ${extra ? takesText(extra, "더 ") : "시간이 더 걸려요"}`
        : "기준을 고치면 줄어들 수 있어요",
    );
    return parts.join(" ");
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class={{ editing }} aria-label="{tag.name} 시험 결과" onkeydown={escape}>
  <div class="photos">
    {#if comparison}
      {const {
        changed: moved,
        unsureBefore,
        unsureAfter,
        answered,
        rightBefore,
        rightAfter,
      } = $derived(comparison)}
      <div class="compare">
        <div>
          <span class="meta">기준을 고친 뒤 값이 바뀐 사진</span>
          <b>{photoCount(moved)}</b>
        </div>
        <div>
          <span class="meta">애매한 사진</span>
          <b><span>{count(unsureBefore)} →</span> {photoCount(unsureAfter)}</b>
        </div>
        <div>
          {#if answered > 0}
            <span class="meta">내가 답한 {photoCount(answered)} 중 AI가 맞힌 사진</span>
            <b><span>{count(rightBefore)} →</span> {photoCount(rightAfter)}</b>
          {:else}
            <span class="meta">사진 몇 장에 답하면 AI가 얼마나 맞혔는지 비교할 수 있어요</span>
          {/if}
        </div>
        {#if changed.size > 0}
          <LinkButton
            aria-pressed={onlyChanged}
            onclick={() => {
              onlyChanged = !onlyChanged;
              picking = null;
            }}
          >
            {onlyChanged ? "모두 보기" : "바뀐 사진만 보기"}
          </LinkButton>
        {/if}
      </div>
    {:else if result.share > MANY && !editing}
      <Notice
        tone="unsure"
        title="{photoCount(shown.length)} 중 {photoCount(
          result.toReview + result.notWorthReviewing,
        )}이 애매해요"
        text={warning}
      >
        {#snippet actions()}<Button onclick={() => (editing = true)}>기준 고치기</Button>{/snippet}
      </Notice>
    {/if}

    {#snippet grid()}
      <div class="line">
        <h2>{title}</h2>
        <span class="sub">{hint}</span>
        {#if !editing && (comparison || result.share <= MANY)}
          <span class="end">
            <LinkButton onclick={() => (editing = true)}>기준 고치기</LinkButton>
          </span>
        {/if}
      </div>
      {#if photos.length > 0}
        <!-- Each list starts at its top. -->
        {#key onlyChanged || tab?.key}
          <ReviewGrid
            scroll
            label={title}
            {photos}
            wrong={marks.wrong}
            answered={marks.answered}
            ontoggle={toggle}
            {describe}
          />
        {/key}
      {:else if now}
        <EmptyState icon={Images} title="여기에 드는 사진이 없어요" />
      {/if}
    {/snippet}
    {#if failed}
      <EmptyState icon={Images} title="시험 결과를 불러오지 못했어요">
        {#snippet actions()}<Button onclick={() => load()}>다시 시도</Button>{/snippet}
      </EmptyState>
    {:else if onlyChanged}
      {@render grid()}
    {:else if tab}
      <Tabs
        label="{tag.name} 값"
        tabs={tabs.map(({ key, label, photos }) => ({
          value: key,
          label,
          count: count(photos.length),
        }))}
        value={tab.key}
        onchange={(key) => {
          wanted = key;
          picking = null;
        }}
      >
        {@render grid()}
      </Tabs>
    {/if}
  </div>
  {#if editing}
    <aside aria-label="기준 고치기">
      <div class="close">
        <IconButton icon={X} label="기준 고치기 닫기" quiet onclick={closeEditor} />
      </div>
      <CriteriaEditor
        {tag}
        ontrial={() => {
          editing = false;
          onlyChanged = false;
        }}
      />
    </aside>
  {/if}
  {#if picking !== null}
    <div class="pick">
      <img src={pictureUrl("tile", picking)} alt="" />
      <ValuePicker
        label="무엇인가요?"
        values={choicesOf(tag)}
        rest="모르겠음"
        chosen={picked}
        onchoose={pick}
      />
    </div>
  {/if}
</section>

<style>
  section {
    display: grid;
    grid-template: minmax(0, 1fr) auto / minmax(0, 1fr);
    min-height: 0;
  }

  .editing {
    grid-template-columns: minmax(0, 1fr) 340px;
  }

  .photos {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
    padding: var(--sp-4) var(--page-x) 0;
  }

  /* The tabs start where the grid does, and only the grid scrolls. */
  .photos :global(.tab-list) {
    flex-wrap: wrap;
    row-gap: var(--sp-2);
    padding: 0;
  }

  .photos :global(.tab-content) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding-top: var(--sp-3);
    overflow: visible;
  }

  .compare {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3) var(--sp-8);
    padding: 14px var(--sp-5);
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .compare > div {
    display: grid;
  }

  .compare b {
    font-size: var(--fs-20);
    line-height: var(--lh-20);
  }

  .compare b > span {
    color: var(--text-2);
    font-weight: var(--fw-normal);
  }

  .compare > :global(button) {
    margin-left: auto;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--sp-2);
  }

  h2 {
    font-size: var(--fs-14);
    line-height: var(--lh-14);
  }

  .end {
    margin-left: auto;
  }

  aside {
    position: relative;
    overflow: auto;
    padding: var(--sp-4) var(--sp-5);
    border-left: 1px solid var(--line);
  }

  .close {
    position: absolute;
    top: var(--sp-3);
    right: var(--sp-3);
  }

  .pick {
    display: flex;
    grid-column: 1 / -1;
    align-items: center;
    gap: var(--sp-3);
    min-height: 56px;
    padding: var(--sp-2) var(--page-x);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
  }

  .pick > :global(.picker) {
    flex: 1;
    min-height: 0;
    padding: 0;
    border: 0;
  }

  .pick img {
    width: 48px;
    height: 36px;
    border-radius: var(--r-photo);
    object-fit: cover;
  }
</style>
