<script lang="ts">
  import { api } from "$lib/api";
  import { confirmAction } from "$lib/confirm";
  import { bytes } from "$lib/format";
  import { checkDocker, docker } from "$lib/stores.svelte";
  import type { PruneReport } from "$lib/types";

  let pruning = $state(false);
  let report = $state<PruneReport | null>(null);

  async function prune() {
    if (!(await confirmAction("Remove unused jobless-developer agent images?", "Prune images"))) return;
    pruning = true;
    try {
      report = await api.pruneImages();
    } finally {
      pruning = false;
    }
  }
</script>

<div class="col">
  <div class="row">
    {#if !docker.status}
      <span class="pill">checking…</span>
    {:else if docker.status.available}
      <span class="pill ok">available</span>
      <span class="dim">Docker {docker.status.version ?? ""}</span>
    {:else}
      <span class="pill err">unavailable</span>
      <span class="err-text small">{docker.status.error}</span>
    {/if}
    <span class="spacer"></span>
    <button class="small" onclick={checkDocker} disabled={docker.checking}>Recheck</button>
    <button class="small" onclick={prune} disabled={pruning || !docker.status?.available}>
      {pruning ? "Pruning…" : "Prune images"}
    </button>
  </div>
  {#if report}
    <div class="small dim">
      Removed {report.imagesRemoved} image{report.imagesRemoved === 1 ? "" : "s"}, reclaimed {bytes(report.bytesReclaimed)}.
    </div>
  {/if}
</div>
