<script lang="ts">
  import Sidebar from "$lib/app/Sidebar.svelte";
  import StatusBar from "$lib/app/StatusBar.svelte";
  import { navigation, type Screen } from "$lib/app/navigation.svelte";
  import type { Component } from "svelte";
  import Jobs from "./screens/jobs/Screen.svelte";
  import People from "./screens/people/Screen.svelte";
  import Photos from "./screens/photos/Screen.svelte";
  import Review from "./screens/review/Screen.svelte";
  import Save from "./screens/save/Screen.svelte";
  import Settings from "./screens/settings/Screen.svelte";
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
</script>

<div class="frame">
  <Sidebar />
  <main><Current /></main>
  <StatusBar />
</div>

<style>
  .frame {
    display: grid;
    grid-template: 1fr var(--statusbar) / var(--sidebar) 1fr;
    height: 100%;
  }

  .frame > :global(footer) {
    grid-column: 1 / -1;
  }

  main {
    overflow: auto;
  }

  @media (max-width: 1159px) {
    .frame {
      grid-template-columns: var(--sidebar-rail) 1fr;
    }
  }
</style>
