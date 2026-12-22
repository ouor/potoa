<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import CircleHelp from "@lucide/svelte/icons/circle-question-mark";
  import Clock from "@lucide/svelte/icons/clock";
  import Minus from "@lucide/svelte/icons/minus";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import ScanLine from "@lucide/svelte/icons/scan-line";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import type { TagState } from "$lib/api";

  type Props = {
    state: TagState | "outdated";
    /** From 0 to 1. Shown for answers of the AI only. */
    probability?: number | null;
  };
  let { state, probability }: Props = $props();

  const looks = {
    auto: { icon: ScanLine, text: "자동" },
    human: { icon: Check, text: "직접 확인" },
    unsure: { icon: CircleHelp, text: "애매" },
    notAnalyzed: { icon: Clock, text: "분석 전" },
    notApplicable: { icon: Minus, text: "해당 안 됨" },
    failed: { icon: TriangleAlert, text: "분석 실패" },
    outdated: { icon: RefreshCw, text: "이전 기준" },
  };
  const look = $derived(looks[state]);
  const percent = $derived(
    typeof probability === "number" && (state === "auto" || state === "unsure")
      ? ` ${Math.round(probability * 100)}%`
      : "",
  );
</script>

<span class={["status", state]}>
  <look.icon size={16} strokeWidth={1.75} />{look.text}{percent}
</span>

<style>
  .status {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--text-2);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
    white-space: nowrap;
  }

  .human {
    color: var(--accent);
  }

  .unsure {
    color: var(--unsure);
  }

  .failed {
    color: var(--danger);
  }
</style>
