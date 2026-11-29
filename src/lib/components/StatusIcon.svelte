<script lang="ts">
  import { CircleAlert, CircleCheck, CircleDashed, CircleSlash, CircleX, LoaderCircle } from "@lucide/svelte";
  import { STATUS_LABEL, statusTone } from "$lib/format";
  import type { RunStatus } from "$lib/types";

  let { status, size = 16 }: { status: RunStatus; size?: number } = $props();
  const tone = $derived(statusTone(status));
</script>

<span class="status-icon {tone}" title={STATUS_LABEL[status]}>
  {#if tone === "working"}
    <LoaderCircle {size} class="spin" />
  {:else if tone === "attention"}
    <CircleDashed {size} />
  {:else if tone === "done"}
    <CircleCheck {size} />
  {:else if tone === "failed"}
    <CircleX {size} />
  {:else if status === "abandoned"}
    <CircleSlash {size} />
  {:else}
    <CircleAlert {size} />
  {/if}
</span>

<style>
  .status-icon {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .working {
    color: var(--info);
  }
  .attention {
    color: var(--warn);
  }
  .done {
    color: var(--ok);
  }
  .failed {
    color: var(--err);
  }
</style>
