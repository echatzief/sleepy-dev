// Stage log model: the blocks built from a stage's event stream, and how they are grouped into
// agent turns for display. Pure — the event merging/subscription lives in StageLog.svelte.
//
// A turn is one assistant message plus the work that follows it: thinking and text before the
// first tool call form the intro; tool calls (and any thinking between them) form the actions.
// Assistant text arriving after a turn has actions starts the next turn. Logs never split a
// turn — they are standalone stream items at the position they arrived.

import type { Usage } from "./types";

export type Block =
  | { t: "assistant"; key: number; text: string; streaming: boolean }
  | { t: "thinking"; key: number; text: string; streaming: boolean; startTs: string | null; endTs: string | null }
  | {
      t: "tool";
      key: number;
      id: string;
      name: string;
      args: unknown;
      output: string | null;
      isError: boolean;
      durationMs: number | null;
    }
  | { t: "log"; key: number; level: string; message: string; ts: string }
  | { t: "usage"; key: number; usage: Usage };

export type ThinkingBlock = Extract<Block, { t: "thinking" }>;
export type AssistantBlock = Extract<Block, { t: "assistant" }>;
export type ToolBlock = Extract<Block, { t: "tool" }>;
export type LogBlock = Extract<Block, { t: "log" }>;

export interface Turn {
  key: number;
  intro: (ThinkingBlock | AssistantBlock)[];
  actions: (ToolBlock | ThinkingBlock)[];
  tools: ToolBlock[];
  usage: Usage | null;
}

export type StreamItem = { kind: "turn"; key: number; turn: Turn } | { kind: "log"; key: number; log: LogBlock };

function addUsage(a: Usage | null, b: Usage): Usage {
  if (!a) return { ...b };
  return {
    input: a.input + b.input,
    output: a.output + b.output,
    cacheRead: a.cacheRead + b.cacheRead,
    cacheWrite: a.cacheWrite + b.cacheWrite,
    cost: a.cost + b.cost,
  };
}

export function groupTurns(blocks: Block[]): StreamItem[] {
  const items: StreamItem[] = [];
  let turn: Turn | null = null;

  const open = (key: number): Turn => {
    const t: Turn = { key, intro: [], actions: [], tools: [], usage: null };
    items.push({ kind: "turn", key, turn: t });
    return t;
  };

  for (const b of blocks) {
    switch (b.t) {
      case "assistant":
        if (!turn || turn.actions.length > 0) turn = open(b.key);
        turn.intro.push(b);
        break;
      case "thinking":
        if (!turn) turn = open(b.key);
        if (turn.actions.length > 0) turn.actions.push(b);
        else turn.intro.push(b);
        break;
      case "tool":
        if (!turn) turn = open(b.key);
        turn.actions.push(b);
        turn.tools.push(b);
        break;
      case "usage":
        if (turn) turn.usage = addUsage(turn.usage, b.usage);
        break;
      case "log":
        items.push({ kind: "log", key: b.key, log: b });
        break;
    }
  }
  return items;
}

/** Wall-clock thinking time in ms, when both ends are known. */
export function thinkingMs(b: ThinkingBlock): number | null {
  if (!b.startTs || !b.endTs) return null;
  const ms = Date.parse(b.endTs) - Date.parse(b.startTs);
  return Number.isFinite(ms) && ms >= 0 ? ms : null;
}
