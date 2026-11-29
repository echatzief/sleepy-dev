<script lang="ts">
  import { X } from "@lucide/svelte";
  let {
    items = $bindable(),
    placeholder = "",
    mono = true,
  }: { items: string[]; placeholder?: string; mono?: boolean } = $props();

  let draft = $state("");

  function add() {
    const v = draft.trim();
    if (!v) return;
    items = [...items, v];
    draft = "";
  }

  function remove(i: number) {
    items = items.filter((_, j) => j !== i);
  }

  function update(i: number, v: string) {
    items = items.map((x, j) => (j === i ? v : x));
  }
</script>

<div class="list">
  {#each items as item, i (i)}
    <div class="item">
      <input type="text" class:mono value={item} oninput={(e) => update(i, e.currentTarget.value)} />
      <button class="icon-btn small" onclick={() => remove(i)} aria-label="Remove"><X size={13} /></button>
    </div>
  {/each}
  <div class="item">
    <input
      type="text"
      class:mono
      {placeholder}
      bind:value={draft}
      onkeydown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          add();
        }
      }}
    />
    <button class="small" onclick={add} disabled={!draft.trim()}>Add</button>
  </div>
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .item {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .item input {
    flex: 1;
  }
</style>
