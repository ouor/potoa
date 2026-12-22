<script lang="ts">
  import AtSign from "@lucide/svelte/icons/at-sign";
  import Calendar from "@lucide/svelte/icons/calendar";
  import CalendarRange from "@lucide/svelte/icons/calendar-range";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import Plus from "@lucide/svelte/icons/plus";
  import SearchIcon from "@lucide/svelte/icons/search";
  import Tag from "@lucide/svelte/icons/tag";
  import User from "@lucide/svelte/icons/user";
  import { commands, type SearchQuery, type Suggestion, type Suggestions } from "$lib/api";
  import { followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import {
    emptyQuery,
    EXAMPLE_COUNT,
    EXAMPLE_TAGS,
    searchExamples,
    targetLabel,
  } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConditionChip from "$lib/ui/ConditionChip.svelte";
  import Joiner from "$lib/ui/Joiner.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import { Command } from "bits-ui";
  import { tick } from "svelte";
  import DateRange from "./DateRange.svelte";

  let text = $state("");
  let open = $state(false);
  let chosen = $state("");
  let answer = $state.raw<(Suggestions & { text: string }) | null>(null);
  /** Without text nothing is chosen until the arrows are used, so a second Enter adds nothing. */
  let moved = $state(false);
  /** Enter came before the suggestions for the text did. */
  let addsFirst = false;
  let picksRange = $state(false);
  /** The focus comes back from choosing dates, which must not open the list again. */
  let staysClosed = false;
  let bar = $state<HTMLDivElement | null>(null);
  let input = $state<HTMLInputElement | null>(null);

  const GROUPS = {
    person: { title: "인물", icon: User },
    value: { title: "태그", icon: Tag },
    date: { title: "날짜", icon: Calendar },
    place: { title: "장소", icon: MapPin },
    account: { title: "출처 계정", icon: AtSign },
  };
  type Kind = keyof typeof GROUPS;

  const typed = $derived(text.trim());
  const hasDates = $derived((library.summary?.dates ?? []).some((source) => source.photos > 0));
  /** Adding one of these would find nothing: at the bottom, and only when asked for by name. */
  const useless = $derived(
    answer?.text.trim() ? answer.items.filter((item) => item.photos === 0) : [],
  );
  /** The kind of the best match comes first, so what Enter adds is always on top. */
  const groups = $derived.by(() => {
    const items = (answer?.items ?? []).filter((item) => item.photos > 0);
    const kinds: Kind[] = [...new Set(items.map((item) => item.target.type))];
    return kinds.map((kind) => ({
      kind,
      ...GROUPS[kind],
      items: items.filter((item) => item.target.type === kind),
    }));
  });
  /** Suggestions for the text before the last key: nothing in them is chosen any more. */
  const late = $derived(typed !== "" && answer?.text !== text);
  /** Dates can also be chosen by hand, unless the text is about something else. */
  const offersRange = $derived(hasDates && (typed === "" || groups.some((g) => g.kind === "date")));
  const onlyUseless = $derived(useless.length > 0 && groups.length === 0);

  /** What the empty field offers: only what finds something. Asked until all is there, and
   * only while the field is empty: an analysis changes the library again and again. */
  let examples = $state.raw<string[]>([]);
  const hasPlaces = $derived((library.summary?.withPlace ?? 0) > 0);
  followLibrary(
    async (isCurrent) => {
      if (search.active || examples.length === EXAMPLE_COUNT) return;
      const offered = await Promise.all(
        ["", ...EXAMPLE_TAGS].map((word) => commands.suggest(word, emptyQuery)),
      );
      if (!isCurrent()) return;
      const items = offered.flatMap((each) => (each.status === "ok" ? each.data.items : []));
      examples = searchExamples(items, library.tags, hasPlaces);
    },
    () => [hasPlaces, search.active],
  );

  const key = (item: Suggestion) => JSON.stringify(item.target);

  $effect(() => {
    if (!open) return;
    const [asked, query] = [text, search.query];
    let current = true;
    void commands.suggest(asked, query).then((result) => {
      if (!current || result.status === "error") return;
      answer = { ...result.data, text: asked };
      // The first one is chosen, so that Enter adds it at once. It is the best match.
      const first = result.data.items.find((item) => item.photos > 0);
      chosen = first && (asked.trim() || moved) ? key(first) : "";
      if (addsFirst && first) add(first);
      addsFirst = false;
    });
    return () => (current = false);
  });

  function add(item: Suggestion) {
    text = "";
    moved = false;
    // Counted for the query before.
    answer = null;
    void search.add(item.target, item.label);
    input?.focus();
    // The photos just found are under the list.
    open = false;
  }

  function change(query: SearchQuery) {
    void search.open(query);
  }

  async function removeAndFocus(query: SearchQuery, index: number) {
    change(query);
    await tick();
    const chips = bar?.querySelectorAll<HTMLElement>("[data-chip]");
    (chips?.[Math.min(index, chips.length - 1)] ?? input)?.focus();
  }

  function chipKey(event: KeyboardEvent, index: number) {
    const chips = [...(bar?.querySelectorAll<HTMLElement>("[data-chip]") ?? [])];
    const condition = search.conditions[index];
    if (event.key === "ArrowLeft") chips[index - 1]?.focus();
    else if (event.key === "ArrowRight") (chips[index + 1] ?? input)?.focus();
    else if (event.key === "Delete" && condition) void removeAndFocus(condition.without, index);
    else if (event.key === "Backspace" && condition) {
      void removeAndFocus(condition.without, Math.max(0, index - 1));
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  function inputKey(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Escape") {
      if (open) {
        open = false;
        event.stopPropagation();
      } else input?.blur();
    } else if (event.key === "ArrowDown" && !open) {
      open = true;
    } else if ((event.key === "Backspace" || event.key === "ArrowLeft") && text === "") {
      const chips = bar?.querySelectorAll<HTMLElement>("[data-chip]");
      const last = chips?.[chips.length - 1];
      if (!last) return;
      event.preventDefault();
      open = false;
      last.focus();
    }
  }

  function left(event: FocusEvent) {
    if (!bar?.contains(event.relatedTarget as Node | null)) open = false;
  }

  export const focus = () => input?.focus();
</script>

{#snippet row(item: Suggestion)}
  {const { icon: Icon } = $derived(GROUPS[item.target.type])}
  <Command.Item value={key(item)} class="menu-item" onSelect={() => add(item)}>
    <Icon size={18} strokeWidth={1.75} />
    <span class="ellipsis">{targetLabel(item.target, item.label, library.tags)}</span>
    <span class="end">{photoCount(item.photos)}</span>
  </Command.Item>
{/snippet}

<Command.Root shouldFilter={false} bind:value={chosen} label="사진 찾기">
  <!-- Focus leaving the whole bar closes the suggestions. -->
  <div class="wrap" bind:this={bar} onfocusout={left} role="search">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class={["bar", { on: open }]}
      onclick={(event) => event.target === event.currentTarget && input?.focus()}
    >
      <SearchIcon size={18} strokeWidth={1.75} />
      {#each search.conditions as condition, index (condition.key)}
        {#if condition.joiner}<Joiner joiner={condition.joiner} />{/if}
        <ConditionChip {condition} onchange={change} onkeydown={(event) => chipKey(event, index)} />
      {/each}
      <Command.Input bind:value={text}>
        {#snippet child({ props })}
          <input
            {...props}
            bind:this={input}
            bind:value={text}
            data-search
            aria-label={search.active ? "조건 추가" : "사진 찾기"}
            aria-expanded={open}
            placeholder={search.active
              ? "조건 추가"
              : examples.length > 0
                ? `${examples.join(", ")}…`
                : "사진 찾기"}
            onclick={() => (open = true)}
            onfocus={() => {
              open = !staysClosed;
              staysClosed = false;
            }}
            oninput={() => {
              open = true;
              moved = false;
              addsFirst = false;
            }}
            onkeydown={(event) => {
              inputKey(event);
              // The keys below must not reach the list, which would act on its hidden choice.
              if (event.key === "Enter" && !event.isComposing) {
                if (!open || !(typed || moved)) return event.stopPropagation();
                if (onlyUseless && !moved) return event.stopPropagation();
                if (answer?.text !== text) {
                  addsFirst = true;
                  return event.stopPropagation();
                }
              }
              const isArrow = event.key === "ArrowDown" || event.key === "ArrowUp";
              if (isArrow && !moved && (!typed || onlyUseless)) {
                // The first press shows the choice where it is.
                moved = true;
                event.preventDefault();
                return event.stopPropagation();
              }
              (props.onkeydown as undefined | ((event: KeyboardEvent) => void))?.(event);
            }}
          />
        {/snippet}
      </Command.Input>
      {#if search.active}
        <Button size="s" variant="ghost" onclick={() => change(emptyQuery)}>모든 사진 보기</Button>
      {:else if !open}
        <Kbd>/</Kbd>
      {/if}
    </div>

    {#if open && answer}
      <!-- Pressing the mouse here must not take the focus from the input. -->
      <div
        class={["menu", "list", { quiet: late || (!moved && (!typed || onlyUseless)) }]}
        onmousedown={(event) => event.preventDefault()}
        onpointermove={() => (moved = true)}
        role="presentation"
      >
        <Command.List>
          {#each groups as group (group.kind)}
            <Command.Group>
              <Command.GroupHeading class="menu-title">{group.title}</Command.GroupHeading>
              <Command.GroupItems>
                {#each group.items as item (key(item))}{@render row(item)}{/each}
              </Command.GroupItems>
              {#if group.kind === "account"}
                <p class="menu-title">X에서 받은 사진의 계정 이름이에요. 사진 속 사람과는 달라요</p>
              {/if}
            </Command.Group>
          {/each}
          {#if offersRange}
            <Command.Item value="range" class="menu-item" onSelect={() => (picksRange = true)}>
              <CalendarRange size={18} strokeWidth={1.75} />기간 직접 고르기
            </Command.Item>
          {/if}
          {#if answer.noPlaces}
            <p class="none">위치 정보가 있는 사진이 없어 장소로 찾을 수 없어요</p>
          {:else if answer.items.length === 0 && answer.text.trim()}
            {const asked = $derived(answer.text.trim())}
            <p class="none">‘{asked}’{josa.pick(asked, "으로/로")} 찾을 수 있는 게 없어요</p>
            <Command.Item
              value="new-tag"
              class="menu-item"
              onSelect={() => {
                navigation.newTag = asked;
                navigation.open("tags");
              }}
            >
              <Plus size={18} strokeWidth={1.75} />‘{asked}’ 태그 만들기
            </Command.Item>
          {:else if groups.length === 0 && !offersRange && !answer.text.trim()}
            <p class="none">더 좁힐 수 있는 조건이 없어요</p>
          {/if}
          {#if useless.length > 0}
            <Command.Group class="useless">
              <Command.GroupHeading class="menu-title">
                {search.active ? "지금 조건과 함께 맞는 사진이 없어요" : "맞는 사진이 없어요"}
              </Command.GroupHeading>
              <Command.GroupItems>
                {#each useless as item (key(item))}{@render row(item)}{/each}
              </Command.GroupItems>
            </Command.Group>
          {/if}
        </Command.List>
        <p class="keys meta">
          <Kbd>↑</Kbd><Kbd>↓</Kbd> 고르기
          <Kbd>Enter</Kbd> 추가
          {#if search.active}<Kbd>Backspace</Kbd> 앞 조건 빼기{/if}
        </p>
      </div>
    {/if}
  </div>
</Command.Root>

<DateRange
  open={picksRange}
  onclose={() => (picksRange = false)}
  onpick={(from, to) => {
    picksRange = false;
    staysClosed = true;
    open = false;
    answer = null;
    text = "";
    void search.add({ type: "date", from, to }, "");
  }}
/>

<style>
  .wrap {
    position: relative;
    padding: var(--sp-4) var(--page-x) 0;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: 48px;
    /* Three lines of chips, then it scrolls. */
    max-height: 124px;
    overflow: auto;
    padding: 7px var(--sp-2) 7px 14px;
    border: 1px solid transparent;
    border-radius: var(--r-l);
    background: var(--surface-2);
    cursor: text;
  }

  .bar > :global(kbd) {
    margin-right: 6px;
    color: var(--text-2);
  }

  .bar:hover {
    border-color: var(--line-strong);
  }

  .bar.on,
  .bar:has(input:focus) {
    border-color: var(--accent);
    background: var(--bg);
    box-shadow: 0 0 0 1px var(--accent);
  }

  input {
    flex: 1;
    min-width: 100px;
    height: 32px;
    padding: 0 2px;
    border: 0;
    outline: 0;
    background: none;
    font-size: var(--fs-16);
  }

  input::placeholder {
    color: var(--text-3);
  }

  .list {
    position: absolute;
    top: calc(100% + 8px);
    display: flex;
    flex-direction: column;
    left: var(--page-x);
    width: min(620px, calc(100% - 2 * var(--page-x)));
    max-height: min(560px, calc(100vh - 160px));
  }

  .list :global([data-command-list]) {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .quiet :global(.menu-item[data-selected]) {
    background: none;
  }

  .list:not(.quiet) :global(.menu-item[data-selected]) {
    background: var(--surface-3);
  }

  .list :global(.useless .menu-item) {
    color: var(--text-3);
  }

  .none {
    padding: 10px;
    color: var(--text-2);
  }

  .keys {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: var(--sp-2);
    padding: 10px 10px var(--sp-1);
    border-top: 1px solid var(--line);
  }

  .keys :global(kbd:not(:first-child):not(:nth-child(2))) {
    margin-left: var(--sp-2);
  }
</style>
