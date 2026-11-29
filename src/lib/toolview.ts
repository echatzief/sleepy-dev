// Presentation logic for pi tool calls in the stage log: human summaries, per-tool view kinds,
// edit diffs and output truncation. Pure functions — no I/O, no Svelte.
//
// Argument shapes follow pi's built-in tools: read{path,offset,limit}, bash{command,timeout},
// edit{path,edits[{oldText,newText}]}, write{path,content}, grep{pattern,path,glob},
// find{pattern,path}, ls{path}. Anything else falls back to a generic args/output view.

export type ToolKind = "read" | "edit" | "write" | "bash" | "grep" | "find" | "ls" | "other";

export interface ToolCall {
  name: string;
  args: unknown;
  output: string | null;
  isError: boolean;
}

/** Container workspace mount (`runtime::CONTAINER_WORKSPACE`), stripped from displayed paths. */
const WORKSPACE = "/workspace";

const KNOWN: ToolKind[] = ["read", "edit", "write", "bash", "grep", "find", "ls"];

export function toolKind(name: string): ToolKind {
  const n = name.toLowerCase();
  return (KNOWN as string[]).includes(n) ? (n as ToolKind) : "other";
}

function obj(args: unknown): Record<string, unknown> {
  return args && typeof args === "object" ? (args as Record<string, unknown>) : {};
}

function str(v: unknown): string | null {
  return typeof v === "string" && v.length > 0 ? v : null;
}

export function displayPath(p: string | null): string {
  if (!p) return ".";
  if (p === WORKSPACE) return ".";
  return p.startsWith(`${WORKSPACE}/`) ? p.slice(WORKSPACE.length + 1) : p;
}

export function toolPath(t: Pick<ToolCall, "args">): string | null {
  const a = obj(t.args);
  return str(a.path) ?? str(a.file_path);
}

export function firstLine(s: string): string {
  const line = s.split("\n")[0];
  return line.length > 140 ? `${line.slice(0, 140)}…` : line;
}

export interface EditPair {
  oldText: string;
  newText: string;
}

export function editPairs(args: unknown): EditPair[] {
  const a = obj(args);
  if (Array.isArray(a.edits)) {
    return a.edits
      .map((e) => obj(e))
      .filter((e) => typeof e.oldText === "string" || typeof e.newText === "string")
      .map((e) => ({ oldText: String(e.oldText ?? ""), newText: String(e.newText ?? "") }));
  }
  if (typeof a.oldText === "string" || typeof a.newText === "string") {
    return [{ oldText: String(a.oldText ?? ""), newText: String(a.newText ?? "") }];
  }
  return [];
}

export type DiffRow = { kind: "ctx" | "add" | "del" | "gap"; text: string };

/**
 * Line diff for a single old→new replacement: shared leading/trailing lines become context
 * (trimmed to `context` lines each side), the middle is shown as removed then added.
 */
export function replacementDiff(oldText: string, newText: string, context = 2): { rows: DiffRow[]; add: number; del: number } {
  const a = oldText.split("\n");
  const b = newText.split("\n");
  let pre = 0;
  while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;

  const rows: DiffRow[] = [];
  if (pre > context) rows.push({ kind: "gap", text: `${pre - context} unchanged line${pre - context === 1 ? "" : "s"}` });
  for (const t of a.slice(Math.max(0, pre - context), pre)) rows.push({ kind: "ctx", text: t });
  const dels = a.slice(pre, a.length - suf);
  const adds = b.slice(pre, b.length - suf);
  for (const t of dels) rows.push({ kind: "del", text: t });
  for (const t of adds) rows.push({ kind: "add", text: t });
  for (const t of a.slice(a.length - suf, a.length - suf + context)) rows.push({ kind: "ctx", text: t });
  if (suf > context) rows.push({ kind: "gap", text: `${suf - context} unchanged line${suf - context === 1 ? "" : "s"}` });
  return { rows, add: adds.length, del: dels.length };
}

export function editStats(args: unknown): { add: number; del: number } {
  let add = 0;
  let del = 0;
  for (const e of editPairs(args)) {
    const d = replacementDiff(e.oldText, e.newText, 0);
    add += d.add;
    del += d.del;
  }
  return { add, del };
}

export function lineCount(s: string): number {
  if (!s) return 0;
  return s.split("\n").length - (s.endsWith("\n") ? 1 : 0);
}

/** One-line action description: verb + subject (+ optional detail). */
export function toolSummary(t: ToolCall): { verb: string; subject: string; detail: string | null } {
  const a = obj(t.args);
  const path = displayPath(toolPath(t));
  switch (toolKind(t.name)) {
    case "read": {
      const off = typeof a.offset === "number" ? a.offset : null;
      const lim = typeof a.limit === "number" ? a.limit : null;
      const detail = off !== null || lim !== null ? `lines ${off ?? 1}–${lim !== null ? (off ?? 1) + lim - 1 : "end"}` : null;
      return { verb: "Read", subject: path, detail };
    }
    case "edit": {
      const n = editPairs(t.args).length;
      return { verb: "Edited", subject: path, detail: n > 1 ? `${n} edits` : null };
    }
    case "write": {
      const content = typeof a.content === "string" ? a.content : "";
      const n = lineCount(content);
      return { verb: "Wrote", subject: path, detail: `${n} line${n === 1 ? "" : "s"}` };
    }
    case "bash":
      return { verb: "Ran", subject: firstLine(str(a.command) ?? ""), detail: null };
    case "grep": {
      const where = [str(a.path) ? displayPath(str(a.path)) : null, str(a.glob)].filter(Boolean).join(" · ");
      return { verb: "Searched for", subject: str(a.pattern) ?? "", detail: where || null };
    }
    case "find":
      return { verb: "Found files", subject: str(a.pattern) ?? "", detail: str(a.path) ? `in ${displayPath(str(a.path))}` : null };
    case "ls":
      return { verb: "Listed", subject: path, detail: null };
    default: {
      const v = a.command ?? a.path ?? a.pattern ?? a.query ?? a.url;
      const subject = typeof v === "string" ? firstLine(v) : t.args == null ? "" : firstLine(JSON.stringify(t.args));
      return { verb: t.name, subject, detail: null };
    }
  }
}

/** "Read 4 files, edited 2 files, ran 1 command" for a group of tool calls. */
export function groupSummary(tools: ToolCall[]): string {
  const files = { read: new Set<string>(), edit: new Set<string>(), write: new Set<string>() };
  let commands = 0;
  let searches = 0;
  let other = 0;
  for (const t of tools) {
    const k = toolKind(t.name);
    if (k === "read" || k === "edit" || k === "write") files[k].add(toolPath(t) ?? "?");
    else if (k === "bash") commands++;
    else if (k === "grep" || k === "find" || k === "ls") searches++;
    else other++;
  }
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  const parts: string[] = [];
  if (files.read.size) parts.push(`read ${plural(files.read.size, "file", "files")}`);
  if (files.edit.size) parts.push(`edited ${plural(files.edit.size, "file", "files")}`);
  if (files.write.size) parts.push(`wrote ${plural(files.write.size, "file", "files")}`);
  if (commands) parts.push(`ran ${plural(commands, "command", "commands")}`);
  if (searches) parts.push(`searched ${plural(searches, "time", "times")}`);
  if (other) parts.push(`used ${plural(other, "tool", "tools")}`);
  const s = parts.join(", ");
  return s ? s[0].toUpperCase() + s.slice(1) : "No actions";
}

/** Head (or tail) of a long text, with how many lines were hidden. */
export function clip(text: string, max: number, from: "head" | "tail" = "head"): { text: string; hidden: number } {
  const lines = text.split("\n");
  if (lines.length <= max) return { text, hidden: 0 };
  const kept = from === "head" ? lines.slice(0, max) : lines.slice(lines.length - max);
  return { text: kept.join("\n"), hidden: lines.length - max };
}

export function prettyJson(v: unknown): string {
  if (typeof v === "string") return v;
  try {
    return JSON.stringify(v, null, 2);
  } catch {
    return String(v);
  }
}
