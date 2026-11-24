<script lang="ts">
  import { ROLE_LABEL } from "$lib/format";
  import type { RoleModel } from "$lib/types";
  import ModelPicker from "./ModelPicker.svelte";

  type Key = "planner" | "implementer" | "reviewer" | "prWriter";
  const KEYS: { key: Key; label: string }[] = [
    { key: "planner", label: ROLE_LABEL.planner },
    { key: "implementer", label: ROLE_LABEL.implementer },
    { key: "reviewer", label: ROLE_LABEL.reviewer },
    { key: "prWriter", label: ROLE_LABEL.pr_writer },
  ];

  let {
    roles = $bindable(),
    nullable = false,
    inherited,
  }: {
    roles: Record<Key, RoleModel | null>;
    nullable?: boolean;
    /** Effective inherited value per role, shown in the "inherit" option. */
    inherited?: Record<Key, RoleModel | null>;
  } = $props();

  function inheritLabel(key: Key) {
    const v = inherited?.[key];
    return v ? `Inherit (${v.model} · ${v.thinking})` : "Inherit";
  }
</script>

<div class="roles">
  {#each KEYS as { key, label } (key)}
    <span class="role">{label}</span>
    <ModelPicker bind:value={roles[key]} {nullable} inheritLabel={inheritLabel(key)} />
  {/each}
</div>

<style>
  .roles {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    gap: 6px 10px;
    align-items: center;
  }
  .role {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
