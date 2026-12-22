<script lang="ts">
  import AtSign from "@lucide/svelte/icons/at-sign";
  import Calendar from "@lucide/svelte/icons/calendar";
  import Check from "@lucide/svelte/icons/check";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import FileX from "@lucide/svelte/icons/file-x";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import {
    commands,
    pictureUrl,
    unwrap,
    type DateSource,
    type FaceId,
    type FileSaveState,
    type PersonId,
    type PhotoDetail,
    type PhotoId,
    type PhotoTag,
    type Tag,
    type ValueId,
  } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { errorWords } from "$lib/app/errors";
  import { isTyping, letter } from "$lib/app/keys";
  import { attempt, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { count, dateText, findValue, josa, pathInFolder, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import DateSetter from "$lib/ui/DateSetter.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import PersonPicker from "$lib/ui/PersonPicker.svelte";
  import Select from "$lib/ui/Select.svelte";
  import StatusMark from "$lib/ui/StatusMark.svelte";
  import { DropdownMenu } from "bits-ui";
  import { onMount } from "svelte";

  type Props = { photos: PhotoId[]; index: number; onmove: (index: number) => void };
  let { photos, index, onmove }: Props = $props();

  const photo = $derived(photos[index]);
  let detail = $state.raw<PhotoDetail | null>(null);
  let failure = $state.raw<unknown>(null);
  let broken = $state<PhotoId | null>(null);
  let showsFaces = $state(false);
  /** The face the pointer is on, in the photo or in the list. */
  let near = $state<FaceId | null>(null);
  let dating = $state.raw<PhotoId[] | null>(null);
  let changing = $state<number | null>(null);
  /** Chosen in the menu; the picker opens once the menu has given the focus back. */
  let changesNext: number | null = null;
  let root = $state<HTMLDivElement | null>(null);

  onMount(() => root?.focus());

  $effect(() => {
    void library.change;
    if (photo === undefined) return;
    const asked = photo;
    let current = true;
    unwrap(commands.getPhoto(asked)).then(
      (data) => {
        if (current) [detail, failure] = [data, null];
      },
      (error) => {
        if (current) [detail, failure] = [null, error];
      },
    );
    return () => (current = false);
  });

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

  // People: every person, then the faces nobody has a name for.

  const people = $derived(
    detail?.people.map((person) => ({
      ...person,
      face: detail?.faces.find((face) => face.person === person.id)?.id ?? null,
    })) ?? [],
  );
  const strangers = $derived(detail?.faces.filter((face) => typeof face.person !== "number") ?? []);
  const nameOf = (person: PersonId | null | undefined) =>
    people.find((candidate) => candidate.id === person)?.name;
  const given = (name: string, particle: "이/가" | "을/를" | "으로/로") =>
    `‘${name}’${josa.pick(name, particle)}`;

  async function addPerson(person: { id: PersonId; name: string }) {
    if (photo === undefined) return;
    await change(
      commands.setPerson([photo], person.id, true),
      () => `이 사진에 ${given(person.name, "을/를")} 붙였어요`,
    );
  }

  async function nameFace(face: FaceId, person: { id: PersonId; name: string }) {
    await change(
      commands.moveFaces([face], { type: "person", id: person.id }),
      () => `이 얼굴을 ${given(person.name, "으로/로")} 정했어요`,
    );
  }

  async function replace(
    old: { id: PersonId; name: string; face: FaceId | null },
    person: { id: PersonId; name: string },
  ) {
    changing = null;
    if (old.face !== null) return nameFace(old.face, person);
    if (photo === undefined) return;
    await change(
      commands.replacePerson([photo], old.id, person.id),
      () => `${given(old.name, "을/를")} ${given(person.name, "으로/로")} 바꿨어요`,
    );
  }

  async function confirmPerson(person: { id: PersonId; name: string }, right: boolean) {
    if (photo === undefined) return;
    await change(
      commands.setPerson([photo], person.id, right),
      () => `${given(person.name, "이/가")} ${right ? "맞다고" : "아니라고"} 했어요`,
    );
  }

  async function removePerson(person: { id: PersonId; name: string }) {
    if (photo === undefined) return;
    await change(
      commands.setPerson([photo], person.id, false),
      () => `이 사진에서 ${given(person.name, "을/를")} 뺐어요`,
    );
  }

  async function resetPerson(person: { id: PersonId; name: string }) {
    if (photo === undefined) return;
    await change(
      commands.setPerson([photo], person.id, null),
      () => `${josa(person.name, "을/를")} AI 판단으로 되돌렸어요`,
    );
  }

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
    if (photo === undefined) return;
    const label = value === null ? "" : (findValue(tag, value)?.label ?? "");
    await change(commands.setTagValue([photo], tag.id, value), () =>
      value === null
        ? `${josa(tag.name, "을/를")} AI 판단으로 되돌렸어요`
        : `${josa(tag.name, "을/를")} ${given(label, "으로/로")} 바꿨어요`,
    );
  }

  // Files

  const SAVED: Record<FileSaveState, string> = {
    notSaved: "저장 안 됨",
    saved: "저장됨",
    changedSince: "저장 뒤 바뀜",
  };
  const states = $derived(new Set(detail?.files.map((file) => file.saved)));
  const keywords = $derived([...new Set(detail?.files.flatMap((file) => file.originalKeywords))]);

  function showFile() {
    const file = detail?.files.find((candidate) => candidate.available);
    if (file) void attempt(commands.showInExplorer(file.id));
  }

  function keydown(event: KeyboardEvent) {
    if (dating || isTyping(event) || event.defaultPrevented) return;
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
        <div
          class="picture"
          style:--ratio={detail && detail.id === photo ? detail.width / detail.height : 1.5}
        >
          {#key photo}
            <img
              src={pictureUrl("full", photo)}
              alt={people.map((person) => person.name).join(", ") || "사진"}
              onerror={() => (broken = photo ?? null)}
            />
          {/key}
          {#if showsFaces && detail?.id === photo}
            {#each detail.faces as face (face.id)}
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
                  <PersonPicker onpick={(person) => nameFace(face.id, person)}>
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

  <aside aria-label="사진 정보">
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
            onclick={() => detail && (dating = [detail.id])}
          >
            {detail.date ? "날짜 바꾸기" : "날짜 정하기"}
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

      <section>
        <div class="heading">
          <h3>인물</h3>
          <PersonPicker onpick={addPerson} without={people.map((person) => person.id)}>
            {#snippet trigger(props)}
              <Button {...props} size="s" variant="ghost" icon={Plus}>인물 추가</Button>
            {/snippet}
          </PersonPicker>
        </div>
        {#each people as person (person.id)}
          <div
            class={["person", { near: person.face !== null && near === person.face }]}
            onpointerenter={() => (near = person.face)}
            onpointerleave={() => (near = null)}
            role="presentation"
          >
            <FaceImage face={person.face} />
            <b class="ellipsis">{person.name}</b>
            <StatusMark state={person.confirmed ? "human" : "auto"} />
            <!-- The picker opens where the menu was. -->
            <span class="more">
              <PersonPicker
                bind:open={
                  () => changing === person.id, (next) => (changing = next ? person.id : null)
                }
                without={people.map((other) => other.id)}
                onpick={(next) => replace(person, next)}
              >
                {#snippet trigger(props)}
                  <span {...props} class="anchor" tabindex="-1" aria-hidden="true"></span>
                {/snippet}
              </PersonPicker>
              <DropdownMenu.Root>
                <DropdownMenu.Trigger
                  class="button ghost s icon-only"
                  aria-label="{person.name} 더 보기"
                >
                  <Ellipsis size={16} strokeWidth={1.75} />
                </DropdownMenu.Trigger>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content
                    class="menu"
                    sideOffset={4}
                    align="end"
                    onCloseAutoFocus={(event) => {
                      if (changesNext === null) return;
                      event.preventDefault();
                      changing = changesNext;
                      changesNext = null;
                    }}
                  >
                    <DropdownMenu.Item class="menu-item" onSelect={() => (changesNext = person.id)}>
                      다른 사람으로 바꾸기
                    </DropdownMenu.Item>
                    <DropdownMenu.Item class="menu-item" onSelect={() => removePerson(person)}>
                      이 사진에서 빼기
                    </DropdownMenu.Item>
                    {#if person.confirmed}
                      <DropdownMenu.Item class="menu-item" onSelect={() => resetPerson(person)}>
                        AI 판단으로 되돌리기
                      </DropdownMenu.Item>
                    {/if}
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>
            </span>
          </div>
        {/each}
        {#each detail.unsurePeople as person (person.id)}
          <div class="person">
            <FaceImage face={null} />
            <b class="ellipsis">아마 {person.name}</b>
            <StatusMark state="unsure" />
            <span class="confirm">
              <IconButton
                icon={Check}
                label="{josa(person.name, '이/가')} 맞아요"
                onclick={() => confirmPerson(person, true)}
              />
              <IconButton
                icon={X}
                label="{josa(person.name, '이/가')} 아니에요"
                onclick={() => confirmPerson(person, false)}
              />
            </span>
          </div>
        {/each}
        {#each strangers as face (face.id)}
          <div
            class={["person", { near: near === face.id }]}
            onpointerenter={() => (near = face.id)}
            onpointerleave={() => (near = null)}
            role="presentation"
          >
            <FaceImage face={face.id} />
            <PersonPicker onpick={(person) => nameFace(face.id, person)}>
              {#snippet trigger(props)}
                <LinkButton {...props}>누구인가요?</LinkButton>
              {/snippet}
            </PersonPicker>
          </div>
        {/each}
        {#if people.length + strangers.length + detail.unsurePeople.length === 0}
          <p class="meta">이 사진에서 찾은 사람이 없어요</p>
        {/if}
      </section>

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
          {#if states.size === 1}<span class="meta">
              {SAVED[[...states][0] ?? "notSaved"]}
            </span>{/if}
        </div>
        {#each detail.files as file (file.id)}
          <div class="file">
            <span class="path">
              <span class="ellipsis" title={file.path}>
                {pathInFolder(file.path, library.folders ?? [])}
              </span>
              {#if !file.available || states.size > 1}
                <span class="meta">{file.available ? SAVED[file.saved] : "찾을 수 없음"}</span>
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

  .person {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 48px;
    margin: 0 calc(-1 * var(--sp-2));
    padding: 0 var(--sp-2);
    border-radius: var(--r-m);
  }

  .person.near {
    background: var(--surface-2);
  }

  .person b {
    flex: 1;
  }

  .confirm {
    display: flex;
    gap: var(--sp-1);
  }

  .more {
    position: relative;
  }

  .anchor {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .more :global(.icon-only) {
    width: var(--h-s);
    padding: 0;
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

    .view {
      margin-inline: 60px;
    }
  }
</style>
