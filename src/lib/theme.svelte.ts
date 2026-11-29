// Appearance preference (System / Light / Dark).
//
// A per-machine view preference, so it lives in `localStorage` rather than the backend. The
// inline script in `app.html` applies the same logic before first paint to avoid a theme flash;
// keep `STORAGE_KEY` and the resolution rules in sync with it.

export type ThemePref = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

const STORAGE_KEY = "sleepy-dev:theme";
const media = () => window.matchMedia("(prefers-color-scheme: dark)");

function readPref(): ThemePref {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    if (v === "light" || v === "dark" || v === "system") return v;
  } catch {
    // storage unavailable — fall through to the default
  }
  return "system";
}

function resolve(pref: ThemePref): ResolvedTheme {
  if (pref !== "system") return pref;
  return media().matches ? "dark" : "light";
}

export const theme = $state<{ pref: ThemePref; resolved: ResolvedTheme }>({
  pref: "system",
  resolved: "dark",
});

function apply(animate: boolean) {
  theme.resolved = resolve(theme.pref);
  const root = document.documentElement;
  if (animate) {
    root.classList.add("theme-transition");
    setTimeout(() => root.classList.remove("theme-transition"), 250);
  }
  root.dataset.theme = theme.resolved;
}

/** Sync with the stored preference and follow OS changes while on "system". */
export function initTheme() {
  theme.pref = readPref();
  apply(false);
  media().addEventListener("change", () => {
    if (theme.pref === "system") apply(true);
  });
}

export function setTheme(pref: ThemePref) {
  theme.pref = pref;
  try {
    localStorage.setItem(STORAGE_KEY, pref);
  } catch {
    // non-persistent this session; still applied below
  }
  apply(true);
}

/** Quick toggle order for the sidebar button. */
export function cycleTheme() {
  const order: ThemePref[] = ["system", "light", "dark"];
  setTheme(order[(order.indexOf(theme.pref) + 1) % order.length]);
}
