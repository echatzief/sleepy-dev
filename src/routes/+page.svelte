<script lang="ts">
  import { goto } from "$app/navigation";
  import StatusBadge from "$lib/components/StatusBadge.svelte";
  import { ago, cost, tokens, usageTitle } from "$lib/format";
  import { runs } from "$lib/stores.svelte";

  let filter = $state("");
  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return runs.list;
    return runs.list.filter(
      (r) =>
        r.title.toLowerCase().includes(q) ||
        r.repoName.toLowerCase().includes(q) ||
        r.branch.toLowerCase().includes(q) ||
        r.status.includes(q),
    );
  });
</script>

<div class="page wide">
  <div class="page-header">
    <h1>Runs</h1>
    <span class="spacer"></span>
    <input type="text" placeholder="Filter…" bind:value={filter} />
    <a href="/new"><button class="primary">New run</button></a>
  </div>

  {#if runs.loaded && runs.list.length === 0}
    <div class="card empty">
      <p>No runs yet. Give an agent a repo and a prompt.</p>
      <a href="/new"><button class="primary">Start a run</button></a>
    </div>
  {:else}
    <div class="card">
      <table class="table">
        <thead>
          <tr>
            <th>Title</th>
            <th>Repo</th>
            <th>Status</th>
            <th>Branch</th>
            <th class="num">Tokens</th>
            <th class="num">Cost</th>
            <th>Updated</th>
          </tr>
        </thead>
        <tbody>
          {#each shown as run (run.id)}
            <tr class="clickable" onclick={() => goto(`/runs/${run.id}`)}>
              <td class="title"><a href="/runs/{run.id}">{run.title}</a></td>
              <td class="dim">{run.repoName}</td>
              <td><StatusBadge status={run.status} /></td>
              <td class="mono dim truncate branch" title={run.branch}>{run.branch}</td>
              <td class="num dim" title={usageTitle(run.usage)}>{tokens(run.usage.input + run.usage.output)}</td>
              <td class="num dim">{cost(run.usage.cost)}</td>
              <td class="dim" title={run.updatedAt}>{ago(run.updatedAt)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .wide {
    max-width: 1300px;
  }
  .num {
    text-align: right;
  }
  .branch {
    max-width: 260px;
  }
  .title a {
    color: var(--text);
    font-weight: 500;
  }
</style>
