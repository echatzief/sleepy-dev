<script lang="ts">
  import { STATUS_LABEL, statusTone } from "$lib/format";
  import type { RunStatus } from "$lib/types";

  let { status }: { status: RunStatus } = $props();
  const tone = $derived(statusTone(status));
</script>

<span class="pill {tone}">
  <span class="dot {tone}"></span>
  {STATUS_LABEL[status]}
</span>

<style>
  .dot {
    width: 6px;
    height: 6px;
  }
</style>
