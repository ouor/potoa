<script lang="ts">
  import UserRound from "@lucide/svelte/icons/user-round";
  import { pictureUrl, type FaceId } from "$lib/api";

  /** `alt` stays empty: the name always stands next to it. */
  let { face, size = 36 }: { face: FaceId | null | undefined; size?: number } = $props();
  let failed = $state<FaceId | null>(null);
</script>

<span class={["face", { square: size >= 96 }]} style:width="{size}px" style:height="{size}px">
  {#if typeof face === "number" && face !== failed}
    <img src={pictureUrl("face", face)} alt="" onerror={() => (failed = face)} />
  {:else}
    <UserRound size={size / 2} strokeWidth={1.75} />
  {/if}
</span>

<style>
  .face {
    display: grid;
    place-items: center;
    flex: none;
    overflow: hidden;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--text-3);
  }

  .square {
    border-radius: var(--r-m);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
