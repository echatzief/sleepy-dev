<script lang="ts">
  import { models, modelInfo } from "$lib/stores.svelte";
  import type { RoleModel, ThinkingLevel } from "$lib/types";

  const LEVELS: ThinkingLevel[] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

  let {
    value = $bindable(),
    nullable = false,
    inheritLabel = "Inherit",
  }: { value: RoleModel | null; nullable?: boolean; inheritLabel?: string } = $props();

  const byProvider = $derived.by(() => {
    const map = new Map<string, typeof models.list>();
    for (const m of models.list) {
      const list = map.get(m.provider) ?? [];
      list.push(m);
      map.set(m.provider, list);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  });

  const info = $derived(modelInfo(value?.model));
  const known = $derived(!!info);
  /** Non-reasoning models only support `off`; unknown models get every level. */
  const levels = $derived(info && !info.reasoning ? (["off"] as ThinkingLevel[]) : LEVELS);

  function setModel(model: string) {
    if (!model) {
      value = null;
      return;
    }
    const m = modelInfo(model);
    let thinking: ThinkingLevel = value?.thinking ?? "medium";
    if (m && !m.reasoning) thinking = "off";
    else if (m && m.reasoning && thinking === "off" && !value) thinking = "medium";
    value = { model, thinking };
  }

  function setThinking(t: string) {
    if (value) value = { ...value, thinking: t as ThinkingLevel };
  }
</script>

<div class="picker">
  {#if models.list.length > 0}
    <select value={value?.model ?? ""} onchange={(e) => setModel(e.currentTarget.value)} class="model">
      {#if nullable}
        <option value="">{inheritLabel}</option>
      {/if}
      {#if value && !known}
        <option value={value.model}>{value.model} (unknown)</option>
      {/if}
      {#each byProvider as [provider, list] (provider)}
        <optgroup label={provider}>
          {#each list as m (m.id)}
            <option value="{m.provider}/{m.id}">{m.name || m.id}{m.reasoning ? "" : " · no reasoning"}</option>
          {/each}
        </optgroup>
      {/each}
    </select>
  {:else}
    <input
      class="model mono"
      type="text"
      placeholder={nullable ? inheritLabel : "provider/model-id"}
      value={value?.model ?? ""}
      onchange={(e) => setModel(e.currentTarget.value.trim())}
    />
  {/if}
  <select
    class="thinking"
    value={value?.thinking ?? ""}
    disabled={!value}
    onchange={(e) => setThinking(e.currentTarget.value)}
    title="Thinking level"
  >
    {#if !value}<option value="">—</option>{/if}
    {#each levels as l (l)}
      <option value={l}>{l}</option>
    {/each}
  </select>
</div>

<style>
  .picker {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .model {
    flex: 1;
    min-width: 0;
  }
  .thinking {
    width: 92px;
    flex-shrink: 0;
  }
</style>
