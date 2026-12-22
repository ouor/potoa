<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import { commands, type FaceId, type Group, type PersonId } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { count, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import RadioCards from "$lib/ui/RadioCards.svelte";
  import { untrack } from "svelte";
  import { groupKey } from "./groups";

  export type MergeSide = {
    group: Group;
    name: string | null;
    photos: number;
    cover: FaceId | null | undefined;
  };
  type Props = {
    /** What becomes one person; `null` keeps the dialog closed. */
    sides: MergeSide[] | null;
    /** "다른 이름 쓰기" after a taken name, "취소" elsewhere. */
    cancel?: string;
    oncancel: () => void;
    onmerged: () => void;
  };
  let { sides, cancel = "취소", oncancel, onmerged }: Props = $props();

  const named = $derived(sides?.filter((side) => side.group.type === "person") ?? []);
  let keep = $state("");
  let working = $state(false);
  $effect(() => {
    const [first] = named;
    untrack(() => (keep = first ? `${first.group.id}` : ""));
  });
  const kept = $derived(named.find((side) => `${side.group.id}` === keep) ?? named[0]);
  /** The rest of many is a number. */
  const shown = $derived(sides?.slice(0, 4) ?? []);

  async function merge() {
    if (!sides) return;
    working = true;
    const person: PersonId | null = kept ? kept.group.id : null;
    const done = await change(
      commands.mergeGroups(
        sides.map(({ group, cover }) => ({ group, faces: cover ? [cover] : [] })),
        person,
      ),
      () =>
        kept?.name ? `${josa(kept.name, "으로/로")} 합쳤어요` : "이름 없는 한 사람으로 합쳤어요",
    );
    working = false;
    if (done) onmerged();
  }
</script>

<Dialog
  open={sides !== null}
  onclose={oncancel}
  title={named.length === 1 && kept?.name
    ? `‘${kept.name}’${josa.pick(kept.name, "와/과")} 같은 사람으로 합칠까요?`
    : "같은 사람으로 합칠까요?"}
>
  <div class="sides">
    {#each shown as side, index (groupKey(side.group))}
      {#if index > 0}<Plus size={18} strokeWidth={1.75} />{/if}
      <span class="side">
        <FaceImage face={side.cover} size={96} />
        <span class="meta">{side.name ?? "이름 없음"}, {photoCount(side.photos)}</span>
      </span>
    {/each}
    {#if (sides?.length ?? 0) > shown.length}
      <span class="sub">외 {count((sides?.length ?? 0) - shown.length)}명</span>
    {/if}
  </div>
  {#if named.length > 1}
    <div class="names">
      <p><b>어떤 이름을 남길까요?</b></p>
      <RadioCards
        label="남길 이름"
        options={named.map((side) => ({
          value: `${side.group.id}`,
          label: side.name ?? "",
          detail: photoCount(side.photos),
        }))}
        value={keep}
        onchange={(next) => (keep = next)}
      />
    </div>
  {/if}
  <p class="sub">합친 뒤에도 바로 취소할 수 있어요</p>
  {#snippet actions()}
    <Button variant="ghost" onclick={oncancel}>{cancel}</Button>
    <Button variant="primary" busy={working && "합치는 중"} onclick={merge}>합치기</Button>
  {/snippet}
</Dialog>

<style>
  .sides {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-4) 0;
  }

  .side {
    display: grid;
    justify-items: center;
    gap: var(--sp-1);
  }

  .names {
    display: grid;
    gap: var(--sp-2);
    padding-bottom: var(--sp-4);
  }
</style>
