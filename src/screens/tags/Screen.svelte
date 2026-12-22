<script lang="ts">
  import { navigation } from "$lib/app/navigation.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import { untrack } from "svelte";
  import List from "./List.svelte";
  import { maker } from "./maker.svelte";
  import New from "./New.svelte";
  import Trial from "./Trial.svelte";
  import { tagsView } from "./view.svelte";

  /** Tags: the list (S4), making one (S5) and the result of the trial (S6). */
  // Another screen may have asked for a tag, or for a new one with a text.
  $effect(() => {
    const { tag, newTag, toStart } = navigation;
    untrack(() => {
      if (toStart && tagsView.current !== "list") tagsView.leave(() => tagsView.openList());
      navigation.toStart = false;
      if (tag !== null) tagsView.openList(tag);
      if (newTag !== null) {
        maker.begin(newTag);
        tagsView.openNew();
      }
      navigation.tag = null;
      navigation.newTag = null;
    });
  });
</script>

{#if tagsView.current === "new"}
  <New />
{:else if tagsView.current === "trial"}
  <Trial />
{:else}
  <List />
{/if}

<ConfirmDialog
  open={tagsView.pending !== null}
  title="고친 기준을 버릴까요?"
  text="시험하지 않은 기준은 저장되지 않아요"
  confirm="버리기"
  cancel="계속 고치기"
  variant="danger"
  oncancel={() => (tagsView.pending = null)}
  onconfirm={() => tagsView.giveUp()}
/>
