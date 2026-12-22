<script lang="ts">
  import type { Section } from "$lib/api";

  type Props = {
    sections: Section[];
    /** The section at the top of the view. */
    current: number;
    onpick: (section: number) => void;
  };
  let { sections, current, onpick }: Props = $props();
  let height = $state(0);

  /** The first section of each year, then the photos without a date. */
  const stops = $derived.by(() => {
    const stops: { label: string; section: number }[] = [];
    sections.forEach(({ kind }, section) => {
      const label = kind.type === "undatedFolder" ? "날짜 모름" : `${kind.year}`;
      if (stops.at(-1)?.label !== label) stops.push({ label, section });
    });
    return stops;
  });
  const now = $derived(stops.findLastIndex((stop) => stop.section <= current));

  /** Evenly fewer when there is no room; the first, the last and the current stay. */
  const shown = $derived.by(() => {
    const room = Math.max(3, Math.floor(height / 36));
    if (stops.length <= room) return stops.map((stop, i) => ({ ...stop, i }));
    const every = (stops.length - 1) / (room - 1);
    const kept = new Set(Array.from({ length: room }, (_, i) => Math.round(i * every)));
    if (now > 0 && !kept.has(now)) {
      const inner = [...kept].slice(1, -1);
      inner.sort((a, b) => Math.abs(a - now) - Math.abs(b - now));
      if (inner[0] !== undefined) kept.delete(inner[0]);
      kept.add(now);
    }
    return stops.map((stop, i) => ({ ...stop, i })).filter(({ i }) => kept.has(i));
  });
</script>

<nav aria-label="연도로 이동" bind:clientHeight={height}>
  {#each shown as { label, section, i } (label)}
    <button
      type="button"
      aria-current={i === now ? "true" : undefined}
      onclick={() => onpick(section)}
    >
      {label}
    </button>
  {/each}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    width: 56px;
    height: 100%;
    padding: var(--sp-3) 0;
  }

  button {
    padding: 6px var(--sp-2);
    border: 0;
    border-radius: var(--r-s);
    background: none;
    color: var(--text-3);
    font-size: var(--fs-12);
    line-height: var(--lh-12);
  }

  button:hover {
    background: var(--surface-2);
  }

  button[aria-current] {
    color: var(--text);
    font-weight: var(--fw-strong);
  }

  button:focus-visible {
    outline-offset: -2px;
  }
</style>
