import type { RunStatus, Stage, StageKind, Usage } from "./types";
import { clock } from "./clock.svelte";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

/** Label of the primary modifier key: ⌘ on macOS, Ctrl elsewhere. */
export const modKey: string = isMac ? "⌘" : "Ctrl";

export function shortcut(key: string): string {
  return isMac ? `⌘${key}` : `Ctrl+${key}`;
}

export function isModKey(e: KeyboardEvent): boolean {
  return isMac ? e.metaKey : e.ctrlKey;
}

export function ago(iso: string | null | undefined): string {
  if (!iso) return "";
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return "";
  const s = Math.max(0, Math.round((clock.now - t) / 1000));
  if (s < 10) return "just now";
  if (s < 60) return `${s}s ago`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ago`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ago`;
  const d = Math.floor(h / 24);
  if (d < 30) return `${d}d ago`;
  return new Date(t).toLocaleDateString();
}

export function absTime(iso: string | null | undefined): string {
  return iso ? new Date(iso).toLocaleString() : "";
}

export function cost(n: number | null | undefined): string {
  if (!n) return "$0.00";
  return n < 1 ? `$${n.toFixed(4)}` : `$${n.toFixed(2)}`;
}

export function tokens(n: number | null | undefined): string {
  if (!n) return "0";
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 2 : 1).replace(/\.?0+$/, "")}k`;
  return `${(n / 1_000_000).toFixed(2).replace(/\.?0+$/, "")}M`;
}

export function usageTotal(u: Usage): number {
  return u.input + u.output + u.cacheRead + u.cacheWrite;
}

export function usageTitle(u: Usage): string {
  return `input ${u.input.toLocaleString()} · output ${u.output.toLocaleString()} · cache read ${u.cacheRead.toLocaleString()} · cache write ${u.cacheWrite.toLocaleString()} · ${cost(u.cost)}`;
}

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(1)} ${units[i]}`;
}

export function duration(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

export function stageDuration(stage: Stage): string {
  if (!stage.startedAt) return "";
  const start = Date.parse(stage.startedAt);
  const end = stage.finishedAt ? Date.parse(stage.finishedAt) : clock.now;
  return duration(Math.max(0, end - start));
}

export const STATUS_LABEL: Record<RunStatus, string> = {
  planning: "Planning",
  awaiting_plan_review: "Plan review",
  implementing: "Implementing",
  reviewing: "Reviewing",
  awaiting_change_review: "Change review",
  writing_pr: "Writing PR",
  awaiting_pr_approval: "PR approval",
  pushing: "Pushing",
  completed: "Completed",
  failed: "Failed",
  abandoned: "Abandoned",
};

export const STAGE_LABEL: Record<StageKind, string> = {
  prepare: "Prepare",
  planner: "Planner",
  implementer: "Implementer",
  reviewer: "Reviewer",
  pr_writer: "PR writer",
  push: "Push",
};

/** "Reviewer pass 2", "Implementer #3", "Planner". */
export function stageLabel(s: Pick<Stage, "kind" | "iteration">): string {
  if (s.kind === "reviewer") return `Reviewer pass ${s.iteration}`;
  return s.iteration > 1 ? `${STAGE_LABEL[s.kind]} #${s.iteration}` : STAGE_LABEL[s.kind];
}

export const ROLE_LABEL = {
  planner: "Planner",
  implementer: "Implementer",
  reviewer: "Reviewer",
  pr_writer: "PR writer",
} as const;

export type StatusTone = "attention" | "working" | "done" | "failed" | "muted";

export function statusTone(s: RunStatus): StatusTone {
  switch (s) {
    case "awaiting_plan_review":
    case "awaiting_change_review":
    case "awaiting_pr_approval":
      return "attention";
    case "failed":
      return "failed";
    case "completed":
      return "done";
    case "abandoned":
      return "muted";
    default:
      return "working";
  }
}

export function needsAttention(s: RunStatus): boolean {
  const t = statusTone(s);
  return t === "attention" || t === "failed";
}

export function isWorking(s: RunStatus): boolean {
  return statusTone(s) === "working";
}

export function isTerminal(s: RunStatus): boolean {
  return s === "completed" || s === "abandoned";
}

export type RunGroupKey = "attention" | "working" | "done" | "abandoned";

export const RUN_GROUPS: { key: RunGroupKey; label: string }[] = [
  { key: "attention", label: "Needs attention" },
  { key: "working", label: "Running" },
  { key: "done", label: "Completed" },
  { key: "abandoned", label: "Abandoned" },
];

export function runGroup(s: RunStatus): RunGroupKey {
  const t = statusTone(s);
  if (t === "attention" || t === "failed") return "attention";
  if (t === "muted") return "abandoned";
  return t;
}

/** Coarse pipeline phases shown as progress in run lists. */
export const PIPELINE_PHASES = ["Plan", "Implement", "Review", "Pull request"] as const;

/**
 * Where a run sits in `PIPELINE_PHASES`: `index` is the current phase (=== length when completed),
 * `waiting` when it's blocked on the user. `null` when the run is failed/abandoned.
 */
export function pipelinePhase(s: RunStatus): { index: number; waiting: boolean } | null {
  switch (s) {
    case "planning":
      return { index: 0, waiting: false };
    case "awaiting_plan_review":
      return { index: 0, waiting: true };
    case "implementing":
      return { index: 1, waiting: false };
    case "reviewing":
      return { index: 2, waiting: false };
    case "awaiting_change_review":
      return { index: 2, waiting: true };
    case "writing_pr":
    case "pushing":
      return { index: 3, waiting: false };
    case "awaiting_pr_approval":
      return { index: 3, waiting: true };
    case "completed":
      return { index: PIPELINE_PHASES.length, waiting: false };
    default:
      return null;
  }
}
