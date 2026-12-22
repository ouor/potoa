<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import X from "@lucide/svelte/icons/x";
  import { commands, type PhotoId } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { library } from "$lib/app/library.svelte";
  import { josa, valueName } from "$lib/text";
  import { DropdownMenu } from "bits-ui";
  import { unsureCondition, type UnsureCondition } from "./unsure";
  import { search } from "$lib/app/search.svelte";

  /** "바다" and "아님" over an unsure photo. Empty when more than one condition is unsure. */
  let { photo, onanswer }: { photo: PhotoId; onanswer: () => void } = $props();
  let asked = $state.raw<UnsureCondition | null>(null);

  $effect(() => {
    let current = true;
    void unsureCondition(photo, search.query, library.tags).then((found) => {
      if (current) asked = found;
    });
    return () => (current = false);
  });

  const name = $derived(
    asked?.type === "person"
      ? (search.people.get(asked.id) ?? "")
      : asked
        ? valueName(asked.tag, asked.value)
        : "",
  );

  async function answer(outcome: ReturnType<typeof commands.setTagValue>, text: string) {
    onanswer();
    await change(outcome, () => text);
  }

  function yes() {
    if (asked?.type === "person") {
      void answer(
        commands.setPerson([photo], asked.id, true),
        `‘${name}’${josa.pick(name, "이/가")} 맞다고 했어요`,
      );
    } else if (asked) {
      void setValue(asked.value.id);
    }
  }

  function setValue(id: number) {
    if (asked?.type !== "value") return;
    const { tag } = asked;
    const value = tag.values.find((candidate) => candidate.id === id);
    if (!value) return;
    const label = value.label;
    return answer(
      commands.setTagValue([photo], tag.id, id),
      `${josa(tag.name, "을/를")} ‘${label}’${josa.pick(label, "으로/로")} 정했어요`,
    );
  }

  function no() {
    if (asked?.type === "person") {
      void answer(
        commands.setPerson([photo], asked.id, false),
        `‘${name}’${josa.pick(name, "이/가")} 아니라고 했어요`,
      );
    } else if (asked?.tag.kind === "yesNo") {
      const { value } = asked;
      const other = asked.tag.values.find((candidate) => candidate.id !== value.id);
      if (other) void setValue(other.id);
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
        <DropdownMenu.Content class="menu" sideOffset={4}>
          <p class="menu-title">{josa(tag.name, "은/는")} 무엇인가요?</p>
          {#each tag.values.filter((other) => other.id !== value.id) as other (other.id)}
            <DropdownMenu.Item class="menu-item" onSelect={() => void setValue(other.id)}>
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
