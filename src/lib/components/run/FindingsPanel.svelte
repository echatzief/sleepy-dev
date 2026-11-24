<script lang="ts">
  import type { Finding, Severity } from "$lib/types";

  let { findings }: { findings: Finding[] } = $props();

  const SEVERITY_TONE: Record<Severity, string> = { critical: "err", major: "attention", minor: "working", nit: "" };
  const STATUS_TONE = { fixed: "ok", dismissed: "", open: "attention" } as const;
  const ORDER: Record<Severity, number> = { critical: 0, major: 1, minor: 2, nit: 3 };

  const passes = $derived.by(() => {
    const m = new Map<number, Finding[]>();
    for (const f of findings) m.set(f.pass, [...(m.get(f.pass) ?? []), f]);
    return [...m.entries()]
      .sort((a, b) => b[0] - a[0])
      .map(([pass, list]) => ({
        pass,
        list: list.sort((a, b) => ORDER[a.severity] - ORDER[b.severity]),
        open: list.filter((f) => f.status === "open").length,
        fixed: list.filter((f) => f.status === "fixed").length,
      }));
  });
</script>

{#if findings.length === 0}
  <div class="empty">No review findings.</div>
{:else}
  <div class="col">
    {#each passes as p (p.pass)}
      <section class="card">
        <div class="card-head">
          <h3>Pass {p.pass}</h3>
          <span class="faint small">{p.list.length} finding{p.list.length === 1 ? "" : "s"}</span>
          {#if p.fixed}<span class="pill ok">{p.fixed} fixed</span>{/if}
          {#if p.open}<span class="pill attention">{p.open} open</span>{/if}
        </div>
        <div class="list">
          {#each p.list as f (f.id)}
            <details class="finding">
              <summary>
                <span class="pill {SEVERITY_TONE[f.severity]} sev">{f.severity}</span>
                <span class="pill {STATUS_TONE[f.status]}">{f.status}</span>
                <span class="title">{f.title}</span>
                <span class="spacer"></span>
                {#if f.file}<span class="mono faint small loc">{f.file}{f.line ? `:${f.line}` : ""}</span>{/if}
              </summary>
              <div class="body">
                <div class="pre">{f.description}</div>
                {#if f.reason}
                  <div class="reason"><span class="faint small">{f.status === "dismissed" ? "Why dismissed" : "Resolution"}</span><div class="pre">{f.reason}</div></div>
                {/if}
              </div>
            </details>
          {/each}
        </div>
      </section>
    {/each}
  </div>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
  }
  .finding {
    border-bottom: 1px solid var(--border);
  }
  .finding:last-child {
    border-bottom: none;
  }
  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    min-width: 0;
  }
  .sev {
    min-width: 54px;
    justify-content: center;
  }
  .title {
    min-width: 0;
  }
  .loc {
    flex-shrink: 0;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    padding: 4px 12px 10px 36px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pre {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .reason {
    border-left: 2px solid var(--border-strong);
    padding-left: 10px;
  }
</style>
