<script lang="ts">
  import { copies } from "$lib/app/copies.svelte";
  import CopyDialog from "$lib/app/copy/Dialog.svelte";
  import { undo, withdrawOutdated } from "$lib/app/changes";
  import { isTyping } from "$lib/app/keys";
  import { library } from "$lib/app/library.svelte";
  import { MENUS, navigation, type Screen } from "$lib/app/navigation.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { saves } from "$lib/app/saves.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import Sidebar from "$lib/app/Sidebar.svelte";
  import StartQuestions from "$lib/app/StartQuestions.svelte";
  import StatusBar from "$lib/app/StatusBar.svelte";
  import TooNew from "$lib/app/TooNew.svelte";
  import { Tooltip } from "bits-ui";
  import { onMount, tick, type Component } from "svelte";
  import { Toaster } from "svelte-sonner";
  import Detail from "./screens/detail/Screen.svelte";
  import Jobs from "./screens/jobs/Screen.svelte";
  import People from "./screens/people/Screen.svelte";
  import Photos from "./screens/photos/Screen.svelte";
  import Review from "./screens/review/Screen.svelte";
  import Save from "./screens/save/Screen.svelte";
  import Settings from "./screens/settings/Screen.svelte";
  import Setup from "./screens/setup/Screen.svelte";
  import Tags from "./screens/tags/Screen.svelte";

  const screens: Record<Screen, Component> = {
    photos: Photos,
    review: Review,
    people: People,
    tags: Tags,
    save: Save,
    settings: Settings,
    jobs: Jobs,
  };
  const Current = $derived(screens[navigation.screen]);

  onMount(() => {
    void settings.load().then(() => settings.current && setup.begin());
    return library.start();
  });

  $effect(() => setup.tellWhenRead());
  $effect(() => saves.follow());
  $effect(() => copies.follow());
  $effect(() => {
    if (library.change.count > 0) void withdrawOutdated();
  });

  let frame = $state<HTMLDivElement | null>(null);

  /** F6 goes round the menu, the content and the status bar. */
  function nextArea(step: number) {
    const areas = [...(frame?.querySelectorAll<HTMLElement>("[data-area]") ?? [])];
    const visible = areas.filter((area) => !area.closest("[inert]"));
    const now = visible.findIndex((area) => area.contains(document.activeElement));
    const area = visible[(now + step + visible.length) % visible.length];
    const first = area?.querySelector<HTMLElement>(
      "[aria-current=page], input, button:not(:disabled, [tabindex='-1']), [tabindex='0']",
    );
    first?.focus();
  }

  async function findPhotos() {
    navigation.open("photos");
    await tick();
    document.querySelector<HTMLInputElement>("[data-search]")?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.defaultPrevented || settings.tooNew) return;
    const modal = document.querySelector("[role=dialog], [role=alertdialog]");
    if (modal) return;
    if (setup.open && event.key !== "F6") return;
    const menu = event.ctrlKey && /^Digit([1-6])$/.exec(event.code)?.[1];
    if (menu) navigation.openMenu(MENUS[Number(menu) - 1] ?? "photos");
    else if (event.ctrlKey && event.code === "KeyF") void findPhotos();
    else if (event.key === "F6") nextArea(event.shiftKey ? -1 : 1);
    else if (isTyping(event)) return;
    else if (event.ctrlKey && event.code === "KeyZ") void undo();
    else if (event.key === "/" && !event.ctrlKey) void findPhotos();
    else return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />

{#if settings.tooNew}
  <TooNew />
{:else}
  <Tooltip.Provider delayDuration={500}>
    <div class="frame" bind:this={frame}>
      <!-- Below the detail view everything keeps its place, but cannot be reached. -->
      {#if setup.open}
        <div class="viewer"><Setup /></div>
      {:else}
        <div class="side" data-area inert={!!navigation.viewer}><Sidebar /></div>
        <main data-area inert={!!navigation.viewer}><Current /></main>
      {/if}
      {#if navigation.viewer}
        {const viewer = $derived(navigation.viewer)}
        <div class="viewer" data-area>
          <Detail
            photos={viewer.photos}
            index={viewer.index}
            onmove={(index) => (viewer.index = index)}
          />
        </div>
      {/if}
      <div class="status" data-area><StatusBar /></div>
    </div>
    <CopyDialog />
  </Tooltip.Provider>

  <StartQuestions />
{/if}

<Toaster
  position="bottom-center"
  visibleToasts={1}
  offset={{ bottom: "56px" }}
  containerAriaLabel="알림"
  toastOptions={{ unstyled: true, classes: { toast: "toast" } }}
/>

<style>
  .frame {
    display: grid;
    grid-template: minmax(0, 1fr) var(--statusbar) / var(--sidebar) minmax(0, 1fr);
    height: 100%;
  }

  .side,
  .status {
    display: grid;
  }

  .status {
    grid-area: 2 / 1 / auto / -1;
  }

  main {
    position: relative;
    overflow: auto;
  }

  .viewer {
    z-index: calc(var(--z-sticky) + 5);
    grid-area: 1 / 1 / auto / -1;
    min-height: 0;
  }

  .side {
    grid-area: 1 / 1;
  }

  main {
    grid-area: 1 / 2;
  }

  @media (max-width: 1159px) {
    .frame {
      grid-template-columns: var(--sidebar-rail) minmax(0, 1fr);
    }
  }
</style>
