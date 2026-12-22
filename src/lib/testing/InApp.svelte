<script lang="ts" generics="Props extends Record<string, unknown>">
  import { Tooltip } from "bits-ui";
  import type { Component } from "svelte";

  /** Gives a screen under test what `App.svelte` puts around it. */
  let { of: Screen, ...props }: { of: Component<Props> } & Props = $props();
</script>

<Tooltip.Provider>
  <Screen {...props as unknown as Props} />
</Tooltip.Provider>
