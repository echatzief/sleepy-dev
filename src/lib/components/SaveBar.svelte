<script lang="ts">
  // Floating "unsaved changes" bar, shown at the bottom of a settings form while it's dirty.
  let { saving, onsave, ondiscard }: { saving: boolean; onsave: () => void; ondiscard: () => void } = $props();
</script>

<div class="savebar fade-in">
  <span>You have unsaved changes</span>
  <span class="spacer"></span>
  <button class="ghost" onclick={ondiscard}>Discard</button>
  <button class="primary" onclick={onsave} disabled={saving}>{saving ? "Saving…" : "Save changes"}</button>
</div>

<style>
  .savebar {
    position: sticky;
    bottom: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px 10px 16px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg-elev);
    box-shadow: var(--shadow-lg);
  }
</style>
