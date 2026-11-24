import { ask } from "@tauri-apps/plugin-dialog";

/** Native yes/no confirmation (window.confirm is not reliable in the webview). */
export function confirmAction(message: string, title = "Confirm", danger = false): Promise<boolean> {
  return ask(message, { title, kind: danger ? "warning" : "info", okLabel: "OK", cancelLabel: "Cancel" });
}
