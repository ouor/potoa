<script lang="ts">
  import { navigation } from "./navigation.svelte";
</script>

<!-- The job states of DESIGN.md chapter 2 belong here, from `commands.getJobs` and the
     `jobs` event. -->
<footer>
  <button onclick={() => navigation.open("jobs")}>작업 보기</button>
  <span>사진은 이 PC 밖으로 나가지 않아요</span>
</footer>

<style>
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--sp-4);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
    color: var(--text-3);
    font-size: var(--fs-13);
  }

  button {
    border: 0;
    background: none;
  }

  @media (max-width: 1159px) {
    span {
      display: none;
    }
  }
</style>
