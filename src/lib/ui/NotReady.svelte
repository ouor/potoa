<script lang="ts">
  /** Stands in for a screen that is not built yet. Remove with the last use. */
  let { title }: { title: string } = $props();
</script>

<section>
  <h1>{title}</h1>
  <p>아직 만들지 않은 화면이에요</p>
</section>

<style>
  section {
    padding: var(--sp-8) var(--page-x);
  }

  h1 {
    font-size: var(--fs-20);
    line-height: var(--lh-20);
    font-weight: var(--fw-strong);
  }

  p {
    margin-top: var(--sp-2);
    color: var(--text-2);
  }
</style>
