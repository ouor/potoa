<script lang="ts">
  import FilePen from "@lucide/svelte/icons/file-pen";
  import Image from "@lucide/svelte/icons/image";
  import Settings from "@lucide/svelte/icons/settings";
  import SquareCheck from "@lucide/svelte/icons/square-check";
  import Tag from "@lucide/svelte/icons/tag";
  import UsersRound from "@lucide/svelte/icons/users-round";
  import { count } from "$lib/text";
  import { library } from "./library.svelte";
  import { APP_NAME } from "./name";
  import { navigation, type Menu } from "./navigation.svelte";

  type Item = { menu: Menu; label: string; icon: typeof Image; todo?: number; unit?: string };
  const items: Item[] = $derived([
    { menu: "photos", label: "사진", icon: Image },
    {
      menu: "review",
      label: "검토",
      icon: SquareCheck,
      todo: library.summary?.toReview ?? 0,
      unit: "장 남음",
    },
    {
      menu: "people",
      label: "인물",
      icon: UsersRound,
      todo: library.summary?.peopleToDo ?? 0,
      unit: "개 남음",
    },
    { menu: "tags", label: "태그", icon: Tag },
    { menu: "save", label: "저장", icon: FilePen },
    { menu: "settings", label: "설정", icon: Settings },
  ]);
</script>

<nav aria-label="주 메뉴">
  <div class="brand">{APP_NAME}</div>
  {#each items as { menu, label, icon: Icon, todo, unit } (menu)}
    <button
      class={{ last: menu === "settings" }}
      aria-current={navigation.screen === menu ? "page" : undefined}
      aria-label={todo ? `${label}, ${count(todo)}${unit}` : label}
      onclick={() => navigation.openMenu(menu)}
    >
      <Icon size={18} strokeWidth={1.75} aria-hidden="true" />
      <span>{label}</span>
      {#if todo}<span class="todo">{count(todo)}</span>{/if}
    </button>
  {/each}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-4) var(--sp-3);
    background: var(--surface-1);
  }

  .brand {
    padding: var(--sp-1) var(--sp-3) var(--sp-4);
    font-size: var(--fs-16);
    line-height: var(--lh-16);
    font-weight: var(--fw-strong);
  }

  button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: 40px;
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: var(--r-m);
    background: none;
    color: var(--text-2);
    font-weight: var(--fw-medium);
    text-align: start;
  }

  button:hover {
    background: var(--surface-2);
  }

  button[aria-current] {
    background: var(--surface-3);
    color: var(--text);
    font-weight: var(--fw-strong);
  }

  .todo {
    margin-left: auto;
    color: var(--text-3);
    font-size: var(--fs-12);
    font-weight: var(--fw-normal);
  }

  .last {
    margin-top: auto;
  }

  @media (max-width: 1159px) {
    nav {
      gap: var(--sp-1);
      padding: var(--sp-3) 6px;
    }

    .brand {
      padding: var(--sp-1) 0 var(--sp-3);
      font-size: var(--fs-14);
      text-align: center;
    }

    button {
      flex-direction: column;
      justify-content: center;
      gap: var(--sp-1);
      height: 56px;
      padding: 0;
      font-size: var(--fs-12);
      line-height: var(--lh-12);
    }

    .todo {
      display: none;
    }
  }
</style>
