<script lang="ts">
  import { checkDocker, docker } from "$lib/stores.svelte";
</script>

{#if docker.status && !docker.status.available}
  <div class="banner">
    <strong>Docker is unavailable.</strong>
    <span class="truncate dim" title={docker.status.error ?? ""}>
      {docker.status.error ?? "Start Docker Desktop to run agents."}
    </span>
    <span class="spacer"></span>
    <button class="small" onclick={checkDocker} disabled={docker.checking}>
      {docker.checking ? "Checking…" : "Retry"}
    </button>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 14px;
    background: var(--err-bg);
    border-bottom: 1px solid rgba(239, 107, 107, 0.35);
    color: var(--err);
    min-width: 0;
  }
  .banner .dim {
    min-width: 0;
  }
</style>
