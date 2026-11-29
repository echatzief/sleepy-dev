<script lang="ts">
  import { ChevronDown, ChevronRight } from "@lucide/svelte";
  import { shortcut } from "$lib/format";
  import type { DiffLine, DiffSide, FileDiff, LineComment } from "$lib/types";

  let {
    files,
    comments = $bindable(),
    editable,
  }: { files: FileDiff[]; comments: LineComment[]; editable: boolean } = $props();

  const CHANGE: Record<FileDiff["change"], { letter: string; tone: string }> = {
    added: { letter: "A", tone: "ok" },
    modified: { letter: "M", tone: "working" },
    deleted: { letter: "D", tone: "err" },
    renamed: { letter: "R", tone: "purple" },
  };

  const stats = $derived(
    new Map(
      files.map((f) => {
        let add = 0;
        let del = 0;
        let lines = 0;
        for (const h of f.hunks)
          for (const l of h.lines) {
            lines++;
            if (l.kind === "add") add++;
            else if (l.kind === "del") del++;
          }
        return [f.path, { add, del, lines }];
      }),
    ),
  );
  const totals = $derived(
    [...stats.values()].reduce((a, s) => ({ add: a.add + s.add, del: a.del + s.del }), { add: 0, del: 0 }),
  );

  let collapsed = $state<Record<string, boolean>>({});
  function isCollapsed(path: string) {
    return collapsed[path] ?? (stats.get(path)?.lines ?? 0) > 600;
  }

  const key = (file: string, side: DiffSide, line: number) => `${file}\u0000${side}\u0000${line}`;
  const commentIndex = $derived.by(() => {
    const m = new Map<string, number[]>();
    comments.forEach((c, i) => {
      const k = key(c.file, c.side, c.line);
      m.set(k, [...(m.get(k) ?? []), i]);
    });
    return m;
  });
  const commentsPerFile = $derived.by(() => {
    const m = new Map<string, number>();
    for (const c of comments) m.set(c.file, (m.get(c.file) ?? 0) + 1);
    return m;
  });

  function lineAnchor(l: DiffLine): { side: DiffSide; line: number } | null {
    if (l.kind === "del") return l.oldNo !== null ? { side: "old", line: l.oldNo } : null;
    return l.newNo !== null ? { side: "new", line: l.newNo } : null;
  }

  let editing = $state<{ file: string; side: DiffSide; line: number; index: number | null; body: string } | null>(null);

  function openNew(file: string, l: DiffLine) {
    if (!editable) return;
    const a = lineAnchor(l);
    if (!a) return;
    editing = { file, ...a, index: null, body: "" };
  }

  function openEdit(i: number) {
    const c = comments[i];
    editing = { file: c.file, side: c.side, line: c.line, index: i, body: c.body };
  }

  function saveComment() {
    if (!editing || !editing.body.trim()) return;
    const c: LineComment = { file: editing.file, line: editing.line, side: editing.side, body: editing.body.trim() };
    if (editing.index === null) comments = [...comments, c];
    else comments = comments.map((x, i) => (i === editing!.index ? c : x));
    editing = null;
  }

  function removeComment(i: number) {
    comments = comments.filter((_, j) => j !== i);
    editing = null;
  }

  function isEditorAt(file: string, l: DiffLine) {
    if (!editing || editing.index !== null || editing.file !== file) return false;
    const a = lineAnchor(l);
    return !!a && a.side === editing.side && a.line === editing.line;
  }

  function lineComments(file: string, l: DiffLine): number[] {
    const a = lineAnchor(l);
    return a ? (commentIndex.get(key(file, a.side, a.line)) ?? []) : [];
  }

  function scrollTo(path: string) {
    collapsed[path] = false;
    document.getElementById(`diff-${path}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function onEditorKey(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      saveComment();
    } else if (e.key === "Escape") {
      editing = null;
    }
  }
</script>

{#snippet editor()}
  {#if editing}
    <tr class="comment-row">
      <td colspan="3">
        <div class="comment-editor">
          <div class="faint small">
            {editing.file}:{editing.line} ({editing.side}) — {editing.index === null ? "new comment" : "edit comment"}
          </div>
          <!-- svelte-ignore a11y_autofocus -->
          <textarea rows="3" bind:value={editing.body} onkeydown={onEditorKey} autofocus placeholder="Comment for the agent…"
          ></textarea>
          <div class="row">
            <button class="primary small" onclick={saveComment} disabled={!editing.body.trim()}>
              {editing.index === null ? "Add comment" : "Update"}
            </button>
            <button class="small" onclick={() => (editing = null)}>Cancel</button>
            <span class="faint small">{shortcut("↩")} to save</span>
          </div>
        </div>
      </td>
    </tr>
  {/if}
{/snippet}

<div class="diff">
  <aside class="files">
    <div class="files-head faint small">
      {files.length} file{files.length === 1 ? "" : "s"}
      <span class="ok-text">+{totals.add}</span>
      <span class="err-text">−{totals.del}</span>
    </div>
    {#each files as f (f.path)}
      {@const s = stats.get(f.path)}
      <button class="file-link" onclick={() => scrollTo(f.path)} title={f.path}>
        <span class="pill {CHANGE[f.change].tone} letter">{CHANGE[f.change].letter}</span>
        <span class="truncate path">{f.path}</span>
        {#if commentsPerFile.get(f.path)}<span class="pill attention">{commentsPerFile.get(f.path)}</span>{/if}
        <span class="counts"><span class="ok-text">+{s?.add}</span> <span class="err-text">−{s?.del}</span></span>
      </button>
    {/each}
  </aside>

  <div class="file-list">
    {#if files.length === 0}
      <div class="empty">No changes.</div>
    {/if}
    {#each files as f (f.path)}
      {@const s = stats.get(f.path)}
      {@const closed = isCollapsed(f.path)}
      <section class="file card" id="diff-{f.path}">
        <button class="file-head" onclick={() => (collapsed[f.path] = !closed)}>
          <span class="caret">{#if closed}<ChevronRight size={14} />{:else}<ChevronDown size={14} />{/if}</span>
          <span class="pill {CHANGE[f.change].tone}">{f.change}</span>
          <span class="mono path">
            {#if f.oldPath && f.oldPath !== f.path}<span class="faint">{f.oldPath} → </span>{/if}{f.path}
          </span>
          <span class="spacer"></span>
          {#if commentsPerFile.get(f.path)}
            <span class="pill attention">{commentsPerFile.get(f.path)} comment{commentsPerFile.get(f.path) === 1 ? "" : "s"}</span>
          {/if}
          <span class="small"><span class="ok-text">+{s?.add}</span> <span class="err-text">−{s?.del}</span></span>
        </button>
        {#if !closed}
          {#if f.binary}
            <div class="faint small pad">Binary file</div>
          {:else if f.hunks.length === 0}
            <div class="faint small pad">No textual changes</div>
          {:else}
            <table class="lines" class:editable>
              <tbody>
                {#each f.hunks as h, hi (hi)}
                  <tr class="hunk"><td colspan="3" class="mono">{h.header}</td></tr>
                  {#each h.lines as l, li (li)}
                    <tr class="line {l.kind}" onclick={() => openNew(f.path, l)}>
                      <td class="no">{l.oldNo ?? ""}</td>
                      <td class="no">{l.newNo ?? ""}</td>
                      <td class="code"
                        ><span class="sign">{l.kind === "add" ? "+" : l.kind === "del" ? "-" : " "}</span>{l.text}</td
                      >
                    </tr>
                    {#each lineComments(f.path, l) as ci (ci)}
                      {#if editing && editing.index === ci}
                        {@render editor()}
                      {:else}
                        <tr class="comment-row">
                          <td colspan="3">
                            <div class="comment">
                              <div class="comment-body">{comments[ci].body}</div>
                              {#if editable}
                                <div class="row">
                                  <button class="link small" onclick={() => openEdit(ci)}>Edit</button>
                                  <button class="link small err-text" onclick={() => removeComment(ci)}>Remove</button>
                                </div>
                              {/if}
                            </div>
                          </td>
                        </tr>
                      {/if}
                    {/each}
                    {#if isEditorAt(f.path, l)}
                      {@render editor()}
                    {/if}
                  {/each}
                {/each}
              </tbody>
            </table>
          {/if}
        {/if}
      </section>
    {/each}
  </div>
</div>

<style>
  .diff {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .files {
    width: 260px;
    flex-shrink: 0;
    position: sticky;
    top: 0;
    max-height: calc(100vh - 220px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 6px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .files-head {
    display: flex;
    gap: 8px;
    padding: 4px 6px 6px;
  }
  .file-link {
    width: 100%;
    height: 28px;
    justify-content: flex-start;
    background: none;
    border-color: transparent;
    box-shadow: none;
    font-weight: 400;
    padding: 0 6px;
    font-size: 12px;
    gap: 6px;
  }
  .letter {
    width: 18px;
    justify-content: center;
    padding: 0;
    font-family: var(--mono);
  }
  .path {
    min-width: 0;
    flex: 1;
    text-align: left;
  }
  .counts {
    font-family: var(--mono);
    font-size: 11px;
    flex-shrink: 0;
  }
  .file-list {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .file {
    overflow: hidden;
  }
  .file-head {
    width: 100%;
    height: 38px;
    justify-content: flex-start;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    box-shadow: none;
    background: var(--bg-elev-2);
    padding: 0 12px;
    position: sticky;
    top: 0;
    z-index: 1;
  }
  .file-head .path {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .caret {
    display: inline-flex;
    color: var(--text-faint);
  }
  .pad {
    padding: 10px 14px;
  }
  .lines {
    width: 100%;
    border-collapse: collapse;
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.5;
  }
  .no {
    width: 1%;
    min-width: 44px;
    padding: 0 8px;
    text-align: right;
    color: var(--text-faint);
    user-select: none;
    vertical-align: top;
    white-space: nowrap;
  }
  .code {
    white-space: pre-wrap;
    word-break: break-all;
    padding: 0 10px 0 4px;
  }
  .sign {
    display: inline-block;
    width: 14px;
    color: var(--text-faint);
    user-select: none;
  }
  .line.add {
    background: var(--add-bg);
  }
  .line.add .no {
    background: var(--add-num-bg);
  }
  .line.del {
    background: var(--del-bg);
  }
  .line.del .no {
    background: var(--del-num-bg);
  }
  .editable .line {
    cursor: pointer;
  }
  .editable .line:hover .code {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .hunk td {
    background: var(--accent-bg);
    color: var(--text-dim);
    padding: 3px 10px;
    font-size: 11.5px;
  }
  .comment-row td {
    padding: 8px 12px 8px 100px;
    background: var(--bg-sunken);
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    font-family: var(--font);
  }
  .comment {
    border-left: 2px solid var(--warn);
    padding: 4px 10px;
    background: var(--bg-elev);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }
  .comment-body {
    white-space: pre-wrap;
    font-size: 13px;
  }
  .comment-editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }
</style>
