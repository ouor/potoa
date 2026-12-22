<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import Users from "@lucide/svelte/icons/users";
  import {
    commands,
    unwrap,
    type FaceId,
    type FaceTarget,
    type Group,
    type GroupDetail,
    type PeopleOverview,
    type PersonId,
  } from "$lib/api";
  import { change, offerBack, undo } from "$lib/app/changes";
  import { errorWords } from "$lib/app/errors";
  import { isTyping } from "$lib/app/keys";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { say, sayError } from "$lib/app/toasts.svelte";
  import { calledText, count, dateText, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import FaceGrid from "$lib/ui/FaceGrid.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import PersonPicker from "$lib/ui/PersonPicker.svelte";
  import SelectionBar from "$lib/ui/SelectionBar.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { DropdownMenu } from "bits-ui";
  import { onMount } from "svelte";
  import { nameError, sayGone, SeenFace } from "./groups";
  import MergeDialog, { type MergeSide } from "./MergeDialog.svelte";

  type Props = { group: Group; onleave: () => void; onopen: (group: Group) => void };
  let { group: opened, onleave, onopen }: Props = $props();

  /** Its faces are in another group now, because the groups were made again. */
  let moved = $state.raw<Group | null>(null);
  const group = $derived(moved ?? opened);

  /** What is typed as the name is for this face, the first one shown. */
  let seen: SeenFace | null = null;
  let detail = $state.raw<GroupDetail | null>(null);
  let failure = $state.raw<unknown>(null);
  let selected = $state.raw<ReadonlySet<FaceId>>(new Set());
  let grid = $state<FaceGrid | null>(null);
  let merged = $state(false);
  let removes = $state(false);

  function load(isCurrent: () => boolean, own: boolean) {
    unwrap(commands.getGroup(group)).then(
      (data) => {
        if (!isCurrent()) return;
        const isUnnamed = group.type === "cluster";
        // Everything was moved away: there is nothing left to show.
        if (data.faces.length === 0 && isUnnamed) return onleave();
        const stays = data.faces.some(({ face }) => face === seen?.face);
        // The group goes on with other people's faces. This screen is about the one seen.
        if (isUnnamed && seen && !stays && !own) return void follow(seen, isCurrent);
        const [first] = data.faces;
        if (!stays) seen = first ? new SeenFace(first.face, first.photo) : null;
        [detail, failure] = [data, null];
      },
      (error) => {
        if (!isCurrent()) return;
        // A group without a name disappears when it is merged or its last face moves.
        if (!detail) failure = error;
        else if (own || !seen) onleave();
        else void follow(seen, isCurrent);
      },
    );
    void commands.getLastChange().then((last) => {
      if (isCurrent()) merged = last.status === "ok" && last.data?.kind === "merge";
    });
  }
  followLibrary(load, () => group);

  /** Goes on with the same face, so that a name half typed is not lost or given to another. */
  async function follow(face: SeenFace, isCurrent: () => boolean) {
    try {
      const next = await face.group(group.id);
      if (!isCurrent()) return;
      if (next === null) {
        if (showsField && text.trim() !== "") sayGone();
        onleave();
      } else if (next !== group.id) moved = { type: "cluster", id: next };
    } catch (error) {
      if (isCurrent()) sayError(error);
    }
  }

  const name = $derived(detail?.name ?? null);
  const faces = $derived(detail?.faces ?? []);
  const photos = $derived([...new Set(faces.map((face) => face.photo))]);
  const chosen = $derived([...selected]);

  function open(index: number) {
    const face = faces[index];
    if (!face) return;
    navigation.view({
      photos,
      index: photos.indexOf(face.photo),
      onclose: (photo) => void grid?.focusFace(faces.find((f) => f.photo === photo)?.face),
    });
  }

  // The name

  let edits = $state(false);
  let text = $state("");
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let merging = $state.raw<MergeSide[] | null>(null);
  const showsField = $derived(detail !== null && (edits || name === null));

  let back = $state<HTMLElement | null>(null);
  onMount(() => back?.querySelector("button")?.focus());

  function edit() {
    text = name ?? "";
    error = null;
    edits = true;
    setTimeout(() => field?.select());
  }

  async function rename() {
    const wanted = text.trim();
    if (wanted === name) return (edits = false);
    error = nameError(wanted);
    if (error) return;
    const outcome = await attempt(
      commands.nameGroup({ group, faces: faces.map(({ face }) => face) }, wanted),
    );
    if (!outcome) return;
    if (outcome.type === "taken") return askMerge(outcome.by);
    edits = false;
    if (group.type === "cluster") onopen({ type: "person", id: outcome.person });
    offerBack(
      outcome.change,
      name ? `${josa(wanted, "으로/로")} 바꿨어요` : `${calledText(wanted)} 이름을 붙였어요`,
    );
  }

  async function askMerge(person: PersonId) {
    const overview: PeopleOverview | undefined = await attempt(commands.getPeople());
    const other = overview?.people.find((candidate) => candidate.id === person);
    if (!other) return;
    merging = [
      { group: { type: "person", id: person }, ...other, cover: other.cover ?? null },
      { group, name, photos: detail?.photos ?? 0, cover: faces[0]?.face ?? null },
    ];
  }

  // Faces

  async function detach() {
    const back = name ? `. 다시 ${josa(name, "으로/로")} 돌아가지 않아요` : "";
    const done = await change(
      commands.moveFaces(chosen, group, { type: "newGroup" }),
      ({ count: moved }) => `얼굴 ${count(moved)}개를 떼어냈어요${back}`,
    );
    if (done) selected = new Set();
  }

  async function move(target: FaceTarget, to: string) {
    const done = await change(
      commands.moveFaces(chosen, group, target),
      ({ count: moved }) => `얼굴 ${count(moved)}개를 ${josa(to, "으로/로")} 옮겼어요`,
    );
    if (done) selected = new Set();
  }

  async function removeName() {
    removes = false;
    if (group.type !== "person") return;
    if ((await attempt(commands.removeName(group.id))) === undefined) return;
    say("이름을 지웠어요. 얼굴은 이름 없는 사람으로 남아 있어요");
    library.changed(true);
    onleave();
  }

  function find() {
    if (group.type !== "person") return;
    void search.open({ ...emptyQuery, people: [group.id] });
    navigation.open("photos");
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || navigation.viewer || event.defaultPrevented) return;
    if (edits) {
      edits = false;
      event.preventDefault();
      return;
    }
    if (isTyping(event)) return;
    event.preventDefault();
    if (selected.size > 0) selected = new Set();
    else onleave();
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="screen">
  <header>
    <span bind:this={back}>
      <IconButton icon={ChevronLeft} label="인물 목록으로" shortcut="Esc" onclick={onleave} />
    </span>
    <FaceImage face={faces[0]?.face} size={64} />
    <div class="who">
      {#if showsField}
        <form
          onsubmit={(event) => {
            event.preventDefault();
            void rename();
          }}
        >
          <TextField
            bind:ref={field}
            bind:value={text}
            aria-label="이름"
            placeholder="누구인가요?"
            maxlength={20}
            {error}
            oninput={() => (error = null)}
          />
          <Button type="submit" variant="primary">{name ? "바꾸기" : "이름 붙이기"}</Button>
          {#if edits}<Button variant="ghost" onclick={() => (edits = false)}>취소</Button>{/if}
        </form>
      {:else if name}
        <div class="line">
          <h1 class="ellipsis">{name}</h1>
          <Button size="s" variant="ghost" onclick={edit}>이름 바꾸기</Button>
        </div>
      {/if}
      {#if detail}
        <!-- Photos the user put here by hand may show no face. -->
        <p class="sub">
          사진 {photoCount(detail.photos)}{detail.photos > photos.length
            ? `, 얼굴이 보이는 사진 ${photoCount(photos.length)}`
            : ""}
        </p>
      {/if}
    </div>
    {#if group.type === "person" && detail}
      <Button onclick={find}>사진에서 찾기</Button>
    {/if}
    {#if detail && (group.type === "person" || merged)}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger aria-label="더 보기" class="button secondary m more">
          <Ellipsis size={18} strokeWidth={1.75} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content class="menu" sideOffset={6} align="end">
            {#if merged}
              <DropdownMenu.Item class="menu-item" onSelect={() => void undo()}>
                직전 합치기 취소
              </DropdownMenu.Item>
            {/if}
            {#if group.type === "person"}
              <DropdownMenu.Item class="menu-item" onSelect={() => (removes = true)}>
                이름 지우기
              </DropdownMenu.Item>
            {/if}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    {/if}
  </header>

  {#if failure}
    <EmptyState icon={Users} title="이 사람을 불러오지 못했어요" text={errorWords(failure).help}>
      {#snippet actions()}<Button onclick={onleave}>인물 목록으로</Button>{/snippet}
    </EmptyState>
  {:else if detail && faces.length === 0}
    <EmptyState
      icon={Users}
      title="얼굴이 보이는 사진이 없어요"
      text="이 사람을 직접 붙인 사진은 사진 화면에서 볼 수 있어요"
    />
  {:else if detail}
    <p class="sub guide">다른 사람 얼굴이 섞였으면 골라서 떼어내세요. 두 번 누르면 사진이 열려요</p>
    <div class="faces">
      <FaceGrid
        bind:this={grid}
        bind:selected
        label={name ? `${name}의 얼굴` : "이 사람의 얼굴"}
        faces={faces.map((face) => face.face)}
        describe={(index) => {
          const date = faces[index]?.date;
          return `${index + 1}번째 얼굴, ${date ? dateText(date.value.slice(0, 10)) : "날짜 모름"}`;
        }}
        inset={selected.size > 0 ? 80 : 0}
        onopen={open}
      />
      {#if selected.size > 0}
        <SelectionBar
          count={selected.size}
          what="얼굴 {count(selected.size)}개"
          onclear={() => (selected = new Set())}
        >
          <PersonPicker
            onpick={(person) => move({ type: "person", id: person.id }, person.name)}
            oncreate={(created) => move({ type: "newPerson", name: created }, created)}
            without={group.type === "person" ? [group.id] : []}
          >
            {#snippet trigger(props)}
              <Button {...props} icon={Users}>다른 사람으로 옮기기</Button>
            {/snippet}
          </PersonPicker>
          <Button variant="primary" onclick={detach}>
            {name ? `${name}에서 떼어내기` : "떼어내기"}
          </Button>
        </SelectionBar>
      {/if}
    </div>
  {/if}
</div>

<MergeDialog
  sides={merging}
  cancel="다른 이름 쓰기"
  oncancel={() => {
    merging = null;
    setTimeout(() => field?.focus());
  }}
  onmerged={() => {
    const [kept] = merging ?? [];
    merging = null;
    edits = false;
    if (kept) onopen(kept.group);
  }}
/>

<ConfirmDialog
  open={removes}
  title="‘{name}’ 이름을 지울까요?"
  text="얼굴은 이름 없는 사람으로 남고, 이 이름으로는 사진을 찾을 수 없게 돼요. 사진 파일은 그대로예요"
  confirm="이름 지우기"
  variant="danger"
  oncancel={() => (removes = false)}
  onconfirm={removeName}
/>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-5) var(--page-x) var(--sp-3) var(--sp-4);
  }

  .who {
    flex: 1;
    min-width: 0;
  }

  .line,
  form {
    display: flex;
    align-items: start;
    gap: var(--sp-2);
  }

  .line {
    align-items: center;
  }

  header :global(.more) {
    width: var(--h-m);
    padding: 0;
  }

  .guide {
    padding: 0 var(--page-x) var(--sp-3);
  }

  .faces {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>
