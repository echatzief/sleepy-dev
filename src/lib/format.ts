import type { RunStatus, Stage, StageKind, Usage } from "./types";
import { clock } from "./clock.svelte";

/** Relative time like `5m ago`; reactive via the shared clock. */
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

/** Elapsed stage time; live while running. */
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
