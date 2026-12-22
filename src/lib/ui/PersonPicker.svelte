<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import { commands, type PersonCard, type PersonId } from "$lib/api";
  import { attempt } from "$lib/app/library.svelte";
  import { count } from "$lib/text";
  import { Command, Popover } from "bits-ui";
  import type { Snippet } from "svelte";
  import FaceImage from "./FaceImage.svelte";

  type Props = {
    open?: boolean;
    /** Above the list, such as a choice between adding and removing. */
    top?: Snippet;
    /** Offers a new name when nobody has the typed one. */
    creates?: boolean;
    /** People not to offer. */
    without?: PersonId[];
    /** On top of the list: those who are likely here. */
    likely?: PersonId[];
    onpick: (person: { id: PersonId; name: string }) => void;
    /** Makes the new person together with the change, so that one undo takes back both. */
    oncreate?: (name: string) => void;
    trigger: Snippet<[props: Record<string, unknown>]>;
  };
  let {
    open = $bindable(false),
    top,
    creates = true,
    without = [],
    likely = [],
    onpick,
    oncreate,
    trigger,
  }: Props = $props();

  let people = $state.raw<PersonCard[]>([]);
  let text = $state("");
  let input = $state<HTMLElement | null>(null);
  const name = $derived(text.trim());
  const found = $derived.by(() => {
    const all = people.filter((p) => !without.includes(p.id) && p.name.includes(name));
    const [first, rest] = [true, false].map((is) =>
      all.filter((p) => likely.includes(p.id) === is),
    );
    return [...(first ?? []), ...(rest ?? [])].slice(0, 50);
  });
  const isNew = $derived(creates && name !== "" && !people.some((p) => p.name === name));

  // Also when it is opened from outside, without the trigger.
  $effect(() => {
    if (!open) return;
    text = "";
    void attempt(commands.getPeople()).then((overview) => (people = overview?.people ?? []));
  });

  function pick(person: { id: PersonId; name: string }) {
    open = false;
    onpick(person);
  }

  async function create() {
    const wanted = name;
    if (oncreate) {
      open = false;
      return oncreate(wanted);
    }
    const id = await attempt(commands.createPerson(wanted));
    if (id !== undefined) pick({ id, name: wanted });
  }
</script>

<Popover.Root bind:open>
  <Popover.Trigger>{#snippet child({ props })}{@render trigger(props)}{/snippet}</Popover.Trigger>
  <Popover.Portal>
    <Popover.Content
      class="menu person-menu"
      sideOffset={6}
      collisionPadding={12}
      onOpenAutoFocus={(event) => {
        // The name field and not what is above it, so that typing works at once.
        event.preventDefault();
        input?.focus();
      }}
    >
      {@render top?.()}
      <Command.Root shouldFilter={false} label="사람 고르기">
        <Command.Input
          bind:ref={input}
          class="person-search"
          bind:value={text}
          placeholder={creates ? "이름 찾기 또는 새 이름" : "이름 찾기"}
          maxlength={20}
        />
        <Command.List>
          {#each found as person (person.id)}
            <Command.Item value={`${person.id}`} class="menu-item" onSelect={() => pick(person)}>
              <FaceImage face={person.cover} size={24} />
              {person.name}
              <span class="end">{count(person.photos)}장</span>
            </Command.Item>
          {/each}
          {#if isNew}
            <Command.Item value="new" class="menu-item" onSelect={create}>
              <Plus size={18} strokeWidth={1.75} />‘{name}’ 새로 만들기
            </Command.Item>
          {:else if found.length === 0}
            <p class="none meta">
              {people.length === 0 ? "아직 이름 붙인 사람이 없어요" : "맞는 이름이 없어요"}
            </p>
          {/if}
        </Command.List>
      </Command.Root>
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>

<style>
  :global(.person-menu) {
    width: 280px;
  }

  :global(.person-search) {
    width: 100%;
    height: var(--h-m);
    margin-bottom: var(--sp-1);
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-m);
    background: var(--bg);
    outline: 0;
  }

  :global(.person-search:focus) {
    border-color: var(--accent);
  }

  :global(.menu-item[data-selected]) {
    background: var(--surface-2);
  }

  .none {
    padding: 10px;
  }
</style>
