<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import X from "@lucide/svelte/icons/x";
  import {
    commands,
    type Doubt,
    type PersonId,
    type PhotoId,
    type Tag,
    type TagValue,
    type ValueId,
  } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { library } from "$lib/app/library.svelte";
  import { findValue, josa, valueName } from "$lib/text";
  import { DropdownMenu } from "bits-ui";
  import { search } from "$lib/app/search.svelte";

  /** "바다" and "아님" over an unsure photo. Empty when more than one condition is unsure. */
  type Props = {
    photo: PhotoId;
    doubts: Doubt[];
    /** Called at once; the promise tells whether the answer was recorded. */
    onanswer: (done: Promise<boolean>) => void;
  };
  let { photo, doubts, onanswer }: Props = $props();

  type Asked = { type: "person"; id: PersonId } | { type: "value"; tag: Tag; value: TagValue };
  const doubt = $derived(doubts.length === 1 ? doubts[0] : undefined);
  const tag = $derived(doubt?.type === "tag" ? library.tag(doubt.id) : undefined);
  const wanted = $derived(
    search.query.values.filter((value) => value.tag === tag?.id).map((value) => value.value),
  );
  /** Of several values asked for, the one the AI saw. */
  let guess = $state<ValueId | null>(null);
  $effect(() => {
    const [id, unclear] = [tag?.id, wanted.length > 1];
    let current = true;
    guess = null;
    if (id === undefined || !unclear) return;
    void commands.getPhoto(photo).then((detail) => {
      if (!current || detail.status === "error") return;
      guess = detail.data.tags.find((answer) => answer.tag === id)?.value ?? null;
    });
    return () => (current = false);
  });
  const asked = $derived.by((): Asked | null => {
    if (doubt?.type === "person") return doubt;
    const id = wanted.length > 1 ? wanted.find((value) => value === guess) : wanted[0];
    const value = tag && id !== undefined ? findValue(tag, id) : undefined;
    return tag && value ? { type: "value", tag, value } : null;
  });

  const name = $derived(
    asked?.type === "person"
      ? (search.people.get(asked.id) ?? "")
      : asked
        ? valueName(asked.tag, asked.value)
        : "",
  );

  /** Chosen in the menu; answered once it has closed, so that the next photo gets the focus. */
  let picked: ValueId | null = null;
  function answer(outcome: ReturnType<typeof commands.setTagValue>, text: string) {
    onanswer(change(outcome, () => text));
  }

  function yes() {
    if (asked?.type === "person") {
      answer(
        commands.setPerson([photo], asked.id, true),
        `‘${name}’${josa.pick(name, "이/가")} 맞다고 했어요`,
      );
    } else if (asked) {
      setValue(asked.value.id);
    }
  }

  function setValue(id: number) {
    if (asked?.type !== "value") return;
    const { tag } = asked;
    const value = tag.values.find((candidate) => candidate.id === id);
    if (!value) return;
    const label = value.label;
    answer(
      commands.setTagValue([photo], tag.id, id),
      `${josa(tag.name, "을/를")} ‘${label}’${josa.pick(label, "으로/로")} 정했어요`,
    );
  }

  function no() {
    if (asked?.type === "person") {
      answer(
        commands.setPerson([photo], asked.id, false),
        `‘${name}’${josa.pick(name, "이/가")} 아니라고 했어요`,
      );
    } else if (asked?.tag.kind === "yesNo") {
      const { value } = asked;
      const other = asked.tag.values.find((candidate) => candidate.id !== value.id);
      if (other) setValue(other.id);
    }
  }
</script>

{#if asked}
  <button type="button" tabindex="-1" data-answer="yes" onclick={yes}>
    <Check size={16} strokeWidth={1.75} /><span class="ellipsis">{name}</span>
  </button>
  {#if asked.type === "value" && asked.tag.kind === "choice"}
    {const { tag, value } = $derived(asked)}
    <DropdownMenu.Root>
      <DropdownMenu.Trigger tabindex={-1} data-answer="no">
        <X size={16} strokeWidth={1.75} />아님
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          class="menu"
          sideOffset={4}
          onCloseAutoFocus={(event) => {
            if (picked === null) return;
            event.preventDefault();
            setValue(picked);
            picked = null;
          }}
        >
          <p class="menu-title">{josa(tag.name, "은/는")} 무엇인가요?</p>
          {#each tag.values.filter((other) => other.id !== value.id) as other (other.id)}
            <DropdownMenu.Item class="menu-item" onSelect={() => (picked = other.id)}>
              {other.label}
            </DropdownMenu.Item>
          {/each}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  {:else}
    <button type="button" tabindex="-1" data-answer="no" onclick={no}>
      <X size={16} strokeWidth={1.75} />아님
    </button>
  {/if}
{/if}
