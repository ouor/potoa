<script lang="ts">
  import Images from "@lucide/svelte/icons/images";
  import ListChecks from "@lucide/svelte/icons/list-checks";
  import Save from "@lucide/svelte/icons/save";
  import Settings from "@lucide/svelte/icons/settings";
  import Tags from "@lucide/svelte/icons/tags";
  import UsersRound from "@lucide/svelte/icons/users-round";
  import { navigation, type Menu } from "./navigation.svelte";

  const items: { menu: Menu; label: string; icon: typeof Images }[] = [
    { menu: "photos", label: "사진", icon: Images },
    { menu: "review", label: "검토", icon: ListChecks },
    { menu: "people", label: "인물", icon: UsersRound },
    { menu: "tags", label: "태그", icon: Tags },
    { menu: "save", label: "저장", icon: Save },
    { menu: "settings", label: "설정", icon: Settings },
  ];
</script>

<nav aria-label="메뉴">
  {#each items as { menu, label, icon: Icon } (menu)}
    <button
      class={{ last: menu === "settings" }}
      aria-current={navigation.screen === menu ? "page" : undefined}
      onclick={() => navigation.open(menu)}
    >
      <Icon size={18} strokeWidth={1.75} aria-hidden="true" />
      {label}
    </button>
  {/each}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-3) var(--sp-2);
    background: var(--surface-1);
  }

  button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: var(--h-m);
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: var(--r-m);
    background: none;
    color: var(--text-2);
    text-align: start;
  }

  button:hover {
    background: var(--surface-2);
  }

  button[aria-current] {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: var(--fw-strong);
  }

  .last {
    margin-top: auto;
  }

  @media (max-width: 1159px) {
    button {
      flex-direction: column;
      gap: var(--sp-1);
      padding: var(--sp-2) 0;
      font-size: var(--fs-12);
      line-height: var(--lh-12);
    }
  }
</style>
