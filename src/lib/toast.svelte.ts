export type ToastKind = "error" | "info" | "success";

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

export const toasts = $state<Toast[]>([]);

let nextId = 1;

export function toast(message: string, kind: ToastKind = "info") {
  const id = nextId++;
  toasts.push({ id, kind, message });
  setTimeout(() => dismiss(id), kind === "error" ? 10_000 : 3500);
}

export function dismiss(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}
