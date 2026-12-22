<script lang="ts">
  import AtSign from "@lucide/svelte/icons/at-sign";
  import Calendar from "@lucide/svelte/icons/calendar";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FileX from "@lucide/svelte/icons/file-x";
  import FolderOutput from "@lucide/svelte/icons/folder-output";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import {
    commands,
    pictureUrl,
    unwrap,
    type DateSource,
    type FaceId,
    type PersonId,
    type PhotoDetail,
    type PhotoId,
    type PhotoTag,
    type Tag,
    type ValueId,
  } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { copies } from "$lib/app/copies.svelte";
  import { errorWords } from "$lib/app/errors";
  import { isTyping, letter } from "$lib/app/keys";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { count, dateText, findValue, josa, pathInFolder, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import DateSetter from "$lib/ui/DateSetter.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import PersonPicker from "$lib/ui/PersonPicker.svelte";
  import Select from "$lib/ui/Select.svelte";
  import StatusMark from "$lib/ui/StatusMark.svelte";
  import { onMount } from "svelte";
  import { nameFace, peopleIn } from "./people";
  import People from "./People.svelte";

  type Props = { photos: PhotoId[]; index: number; onmove: (index: number) => void };
  let { photos, index, onmove }: Props = $props();

  const photo = $derived(photos[index]);
  let detail = $state.raw<PhotoDetail | null>(null);
  /** What `library.made` was when `detail` was asked for. */
  let asOf = $state(0);
  let failure = $state.raw<unknown>(null);
  let broken = $state<PhotoId | null>(null);
  let showsFaces = $state(false);
  /** The face the pointer is on, in the photo or in the list. */
  let near = $state<FaceId | null>(null);
  let dating = $state.raw<PhotoId[] | null>(null);
  let root = $state<HTMLDivElement | null>(null);

  onMount(() => root?.focus());

  function load(isCurrent: () => boolean) {
    if (photo === undefined) return;
    const asked = library.made;
    unwrap(commands.getPhoto(photo)).then(
      (data) => {
        if (isCurrent()) [detail, failure, asOf] = [data, null, asked];
      },
      (error) => {
        if (isCurrent()) [detail, failure] = [null, error];
      },
    );
  }
  followLibrary(load, () => photo);
  /**
   * What is known about the photo on screen. After moving on it is empty for a moment: the
   * side still tells about the photo before, and takes no answers.
   */
  const shown = $derived(detail?.id === photo ? detail : null);
  const people = $derived(peopleIn(detail));
  const nameOf = (person: PersonId | null | undefined) =>
    people.find((candidate) => candidate.id === person)?.name;

  // The neighbours are fetched early, so that moving on shows them at once.
  $effect(() => {
    for (const next of [photos[index + 1], photos[index - 1]]) {
      if (next !== undefined) new Image().src = pictureUrl("full", next);
    }
  });

  const go = (step: number) => {
    const next = index + step;
    if (next >= 0 && next < photos.length) onmove(next);
  };

  // Dates

  const SOURCES: Record<DateSource, string> = {
    capture: "사진 정보에 적혀 있어요",
    fileName: "파일 이름에 적혀 있어요",
    post: "X에 올라온 날이라 찍은 날과 다를 수 있어요",
    human: "앱 안에만 있어요",
  };

  // Tags

  const rows = $derived(
    detail?.tags.flatMap((answer) => {
      const tag = library.tag(answer.tag);
      return tag ? [{ tag, answer }] : [];
    }) ?? [],
  );

  function shownValue(tag: Tag, answer: PhotoTag): string | undefined {
    const label = typeof answer.value === "number" ? findValue(tag, answer.value)?.label : "";
    if (answer.state === "unsure") return `아마 ${label}`;
    if (answer.state === "notAnalyzed") return "분석 전";
    if (answer.state === "failed") return "분석 실패";
    if (answer.state === "notApplicable") return "해당 안 됨";
    return label;
  }

  async function setValue(tag: Tag, value: ValueId | null) {
    if (!shown) return;
    const label = value === null ? "" : (findValue(tag, value)?.label ?? "");
    await change(commands.setTagValue([shown.id], tag.id, value), () =>
      value === null
        ? `${josa(tag.name, "을/를")} AI 판단으로 되돌렸어요`
        : `${josa(tag.name, "을/를")} ‘${label}’${josa.pick(label, "으로/로")} 바꿨어요`,
    );
  }

  // Files

  /**
   * Only what is certain. Not having written tags is nothing that is missing, and what
   * another program did to the tags since is not known (R27).
   */
  function writtenWords({ saved }: PhotoDetail["files"][number]): string | null {
    if (saved === "notSaved") return null;
    return saved === "changedSince" ? "태그를 쓴 적 있음" : "파일에 태그 있음";
  }
  /** The same for every file is said once. */
  const all = $derived.by(() => {
    const [first, ...others] = new Set(detail?.files.map(writtenWords));
    return others.length === 0 ? (first ?? null) : null;
  });
  const keywords = $derived([...new Set(detail?.files.flatMap((file) => file.originalKeywords))]);

  function copy() {
    if (!shown) return;
    // Named after the search that led here.
    const query = navigation.screen === "photos" ? search.shown : emptyQuery;
    copies.shown = { target: { query, photos: [shown.id] } };
  }

  function showFile() {
    const file = shown?.files.find((candidate) => candidate.available);
    if (file) void attempt(commands.showInExplorer(file.id));
  }

  /**
   * The second press of a double click on a photo in the list lands here and would mark
   * the text. Marking it on purpose starts with a press of its own.
   */
  let pressed = false;
  function mousedown(event: MouseEvent) {
    if (event.detail > 1 && !pressed) event.preventDefault();
    else pressed = true;
  }

  function keydown(event: KeyboardEvent) {
    if (dating || copies.shown || isTyping(event) || event.defaultPrevented) return;
    const inControl = (event.target as HTMLElement).closest("[role=combobox]");
    if (event.key === "ArrowLeft") go(-1);
    else if (event.key === "ArrowRight") go(1);
    else if (event.key === "Escape") navigation.closeViewer();
    else if (inControl) return;
    else if (letter(event) === "F") showsFaces = !showsFaces;
    else if (letter(event) === "D" && photo !== undefined) dating = [photo];
    else if (letter(event) === "E") showFile();
    else return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />
<svelte:document onmousedown={mousedown} />

<div class="detail" bind:this={root} tabindex="-1" role="region" aria-label="사진 상세">
  <div class="stage">
    <div class="top">
      <Button variant="ghost" icon={ChevronLeft} onclick={() => navigation.closeViewer()}>
        목록으로 <Kbd>Esc</Kbd>
      </Button>
      <span class="sub place" aria-live="polite">{count(index + 1)} / {count(photos.length)}</span>
      <Button
        variant={showsFaces ? "secondary" : "ghost"}
        aria-pressed={showsFaces}
        onclick={() => (showsFaces = !showsFaces)}
      >
        얼굴 표시 <Kbd>F</Kbd>
      </Button>
    </div>
    <div class="view">
      {#if photo !== undefined && broken !== photo}
        <!-- The box has the shape of the photo, so that faces fit before it is loaded. -->
        <div class="picture" style:--ratio={shown ? shown.width / shown.height : 1.5}>
          {#key photo}
            <img
              src={pictureUrl("full", photo)}
              alt={people.map((person) => person.name).join(", ") || "사진"}
              onerror={() => (broken = photo ?? null)}
            />
          {/key}
          {#if showsFaces && shown}
            {#each shown.faces as face (face.id)}
              <div
                class={["face", { near: near === face.id }]}
                style:left="{face.area.left * 100}%"
                style:top="{face.area.top * 100}%"
                style:width="{face.area.width * 100}%"
                style:height="{face.area.height * 100}%"
                onpointerenter={() => (near = face.id)}
                onpointerleave={() => (near = null)}
                role="presentation"
              >
                {#if nameOf(face.person)}
                  <span class="name">{nameOf(face.person)}</span>
                {:else}
                  <PersonPicker
                    likely={shown.peopleWithoutFace}
                    onpick={(person) => nameFace(face.id, person)}
                  >
                    {#snippet trigger(props)}
                      <button type="button" {...props} class="name">누구인가요?</button>
                    {/snippet}
                  </PersonPicker>
                {/if}
              </div>
            {/each}
          {/if}
        </div>
      {:else}
        <div class="missing sub">
          <FileX size={32} strokeWidth={1.75} />
          이 사진은 지금 볼 수 없어요
        </div>
      {/if}
    </div>
    <span class="move previous">
      <IconButton
        icon={ChevronLeft}
        label="이전 사진"
        shortcut="←"
        size="l"
        disabled={index === 0}
        onclick={() => go(-1)}
      />
    </span>
    <span class="move next">
      <IconButton
        icon={ChevronRight}
        label="다음 사진"
        shortcut="→"
        size="l"
        disabled={index === photos.length - 1}
        onclick={() => go(1)}
      />
    </span>
  </div>

  <aside class={{ late: detail && !shown }} aria-label="사진 정보">
    {#if failure}
      <Notice tone="danger" title={errorWords(failure).title} />
    {:else if detail}
      <section class="date">
        <div class="heading">
          <h3>{detail.date ? dateText(detail.date.value) : "날짜 모름"}</h3>
          <Button
            size="s"
            variant={detail.date ? "ghost" : "secondary"}
            icon={detail.date ? undefined : Calendar}
            title="D"
            onclick={() => photo !== undefined && (dating = [photo])}
          >
            {detail.date ? "앱에서만 날짜 바꾸기" : "날짜 정하기"}
          </Button>
        </div>
        {#if detail.date}
          <p class="meta">
            <b>{SOURCE_NAMES[detail.date.source]}</b>
            {SOURCES[detail.date.source]}
          </p>
        {/if}
        {#each detail.accounts as account (account)}
          <p class="fact sub">
            <AtSign size={16} strokeWidth={1.75} />출처 계정
            <LinkButton
              title="이 계정의 사진 찾기"
              onclick={() => {
                void search.open({ ...emptyQuery, accounts: [account] });
                navigation.open("photos");
              }}
            >
              {account}
            </LinkButton>
          </p>
        {/each}
        <p class={["fact", detail.place.length ? "sub" : "meta"]}>
          <MapPin size={16} strokeWidth={1.75} />
          {detail.place.length ? detail.place.slice(-2).join(" ") : "위치 모름"}
        </p>
      </section>

      <People {detail} {shown} {asOf} bind:near />

      <section>
        <div class="heading"><h3>태그</h3></div>
        {#each rows as { tag, answer } (tag.id)}
          <div class="tag">
            <span class="sub">{tag.name}</span>
            <Select
              label={tag.name}
              options={tag.values.map(({ id, label }) => ({ value: `${id}`, label }))}
              value={answer.state === "human" || answer.state === "auto" ? `${answer.value}` : null}
              text={shownValue(tag, answer)}
              unsure={answer.state === "unsure"}
              onchange={(value) => setValue(tag, Number(value))}
            />
            <StatusMark state={answer.state} probability={answer.probability} />
          </div>
          {#if answer.state === "human" || answer.state === "notApplicable" || answer.outdated}
            <p class="under meta">
              {#if answer.state === "human"}
                <LinkButton onclick={() => setValue(tag, null)}>AI 판단으로 되돌리기</LinkButton>
              {:else if answer.state === "notApplicable"}
                일반 사진이 아니라 보지 않았어요
              {/if}
              {#if answer.outdated}<StatusMark state="outdated" />{/if}
            </p>
          {/if}
        {/each}
      </section>

      <section class="files">
        <div class="heading">
          <h3>파일 {count(detail.files.length)}개</h3>
          {#if all}<span class="meta">{all}</span>{/if}
          <Button size="s" icon={FolderOutput} onclick={copy}>폴더로 복사</Button>
        </div>
        {#each detail.files as file (file.id)}
          <div class="file">
            <span class="path">
              <span class="ellipsis" title={file.path}>
                {pathInFolder(file.path, library.folders ?? [])}
              </span>
              {#if !file.available}
                <span class="meta">찾을 수 없음</span>
              {:else if !all && writtenWords(file)}
                <span class="meta">{writtenWords(file)}</span>
              {/if}
            </span>
            <Button
              size="s"
              disabled={!file.available}
              onclick={() => attempt(commands.showInExplorer(file.id))}
            >
              탐색기에서 열기
            </Button>
          </div>
        {/each}
        {#if keywords.length > 0}
          <p class="meta">파일에 원래 있던 태그: {keywords.join(", ")}</p>
        {/if}
      </section>
    {/if}
  </aside>
</div>

<DateSetter photos={dating} onclose={() => (dating = null)} />

<style>
  .detail {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    height: 100%;
    background: var(--bg);
    outline: 0;
  }

  .stage {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface-1);
  }

  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
  }

  .place {
    margin-left: auto;
  }

  .view {
    display: grid;
    place-items: center;
    flex: 1;
    min-height: 0;
    container-type: size;
    margin: 0 72px var(--sp-6);
  }

  .picture {
    position: relative;
    width: min(100cqw, 100cqh * var(--ratio));
    aspect-ratio: var(--ratio);
  }

  .picture img {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: var(--r-photo);
    object-fit: contain;
  }

  .missing {
    display: grid;
    justify-items: center;
    gap: var(--sp-3);
  }

  .face {
    position: absolute;
    border: 2px solid #fff;
    border-radius: var(--r-s);
    box-shadow:
      0 0 0 1px rgb(0 0 0 / 0.6),
      inset 0 0 0 1px rgb(0 0 0 / 0.4);
  }

  .face.near {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px #fff;
  }

  .name {
    position: absolute;
    top: calc(100% + 6px);
    left: 50%;
    z-index: 1;
    padding: 2px var(--sp-2);
    border: 0;
    border-radius: 4px;
    background: var(--raised);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
    font-weight: var(--fw-strong);
    white-space: nowrap;
    translate: -50%;
  }

  button.name {
    color: var(--accent);
  }

  .move {
    position: absolute;
    top: 50%;
    translate: 0 -50%;
  }

  .move > :global(.icon-button) {
    background: var(--raised);
  }

  .previous {
    left: var(--sp-4);
  }

  .next {
    right: var(--sp-4);
  }

  aside {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    overflow: auto;
    padding: var(--sp-5);
    border-left: 1px solid var(--line);
    scrollbar-color: var(--surface-3) transparent;
    scrollbar-width: thin;
  }

  /* Only when it takes long enough to notice. */
  .late {
    opacity: 0.5;
    transition: opacity var(--t-fast) var(--ease) 200ms;
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-height: var(--h-s);
  }

  .date {
    display: grid;
    gap: var(--sp-1);
  }

  .date b {
    color: var(--text);
  }

  .fact {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .tag {
    display: grid;
    grid-template-columns: 88px minmax(0, 1fr) 82px;
    align-items: center;
    gap: var(--sp-2);
    min-height: 40px;
  }

  .tag > :global(.status) {
    justify-self: end;
  }

  .under {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: 2px 0 var(--sp-2) 96px;
  }

  .under > :global(button) {
    font-size: inherit;
  }

  .file {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 40px;
  }

  .path {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  @media (max-width: 1159px) {
    .detail {
      grid-template-columns: minmax(0, 1fr) 340px;
    }

    /* Room for "아마 해당 없음". */
    .tag {
      grid-template-columns: 72px minmax(0, 1fr) 82px;
    }

    .view {
      margin-inline: 60px;
    }
  }
</style>
