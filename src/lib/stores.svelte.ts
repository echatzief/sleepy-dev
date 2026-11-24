// Global app state, kept live from backend events.

import { api, onRunUpdated, onStageEvent } from "./api";
import type {
  DockerStatus,
  GlobalSettings,
  HostAccount,
  LineComment,
  ModelInfo,
  Repo,
  Run,
  RunId,
  StageEvent,
} from "./types";

export const runs = $state({ list: [] as Run[], loaded: false });
export const docker = $state({ status: null as DockerStatus | null, checking: false });
export const repos = $state({ list: [] as Repo[], loaded: false });
export const hosts = $state({ list: [] as HostAccount[], loaded: false });
export const models = $state({ list: [] as ModelInfo[], loaded: false, loading: false, error: null as string | null });
export const settings = $state({ value: null as GlobalSettings | null });

/** Unsent review comments per run, kept across navigation. */
export const draftComments = $state<Record<RunId, LineComment[]>>({});

type Listener<T> = (value: T) => void;
const runListeners = new Set<Listener<Run>>();
const stageListeners = new Set<Listener<StageEvent>>();

export function subscribeRun(fn: Listener<Run>): () => void {
  runListeners.add(fn);
  return () => runListeners.delete(fn);
}

export function subscribeStageEvents(fn: Listener<StageEvent>): () => void {
  stageListeners.add(fn);
  return () => stageListeners.delete(fn);
}

function upsertRun(run: Run) {
  const i = runs.list.findIndex((r) => r.id === run.id);
  if (i >= 0) runs.list[i] = run;
  else {
    runs.list.unshift(run);
    runs.list.sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  }
}

export async function loadRuns() {
  runs.list = await api.listRuns();
  runs.loaded = true;
}

export async function loadRepos() {
  repos.list = await api.listRepos();
  repos.loaded = true;
}

export async function loadHosts() {
  hosts.list = await api.listHostAccounts();
  hosts.loaded = true;
}

export async function loadSettings() {
  settings.value = await api.getSettings();
}

/** Loads the model list once (cached in the DB); `refresh` asks pi again. */
export async function loadModels(refresh = false) {
  if (models.loading || (models.loaded && !refresh)) return;
  models.loading = true;
  try {
    models.list = await api.listModels(refresh, { quiet: !refresh });
    models.error = null;
    models.loaded = true;
  } catch (e) {
    models.error = (e as Error).message;
  } finally {
    models.loading = false;
  }
}

export async function checkDocker() {
  docker.checking = true;
  try {
    docker.status = await api.dockerStatus({ quiet: true });
  } catch (e) {
    docker.status = { available: false, version: null, error: (e as Error).message };
  } finally {
    docker.checking = false;
  }
}

let initialized = false;

/** Wires event listeners and loads the initial state. Call once from the root layout. */
export async function initApp() {
  if (initialized) return;
  initialized = true;
  await onRunUpdated((run) => {
    upsertRun(run);
    for (const fn of runListeners) fn(run);
  });
  await onStageEvent((ev) => {
    for (const fn of stageListeners) fn(ev);
  });
  const pollDocker = async () => {
    await checkDocker();
    setTimeout(pollDocker, docker.status?.available ? 60_000 : 10_000);
  };
  void pollDocker();
  await Promise.allSettled([loadRuns(), loadRepos(), loadSettings(), loadHosts()]);
}

export function modelInfo(ref: string | null | undefined): ModelInfo | undefined {
  if (!ref) return undefined;
  return models.list.find((m) => `${m.provider}/${m.id}` === ref);
}
