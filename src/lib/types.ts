// Mirror of src-tauri/src/types/. Keep in sync.

export type RunId = string;
export type Id = number;

export type Role = "planner" | "implementer" | "reviewer" | "pr_writer";
export const ROLES: Role[] = ["planner", "implementer", "reviewer", "pr_writer"];

export type ThinkingLevel = "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max";

export interface RoleModel {
  model: string;
  thinking: ThinkingLevel;
}

export interface RoleModelOverrides {
  planner: RoleModel | null;
  implementer: RoleModel | null;
  reviewer: RoleModel | null;
  prWriter: RoleModel | null;
}

export interface RoleModels {
  planner: RoleModel;
  implementer: RoleModel;
  reviewer: RoleModel;
  prWriter: RoleModel;
}

export interface Resources {
  cpus: number;
  memoryMb: number;
}

export interface GlobalSettings {
  roles: RoleModels;
  maxConcurrentContainers: number;
  reviewMaxPasses: number;
  resources: Resources;
  piVersion: string;
  defaultAllowlist: string[];
  branchPattern: string;
}

export type PromptScope = "global" | "repo";

export interface PromptVersion {
  id: Id;
  role: Role;
  scope: PromptScope;
  repoId: Id | null;
  version: number;
  content: string;
  createdAt: string;
}

export interface ModelInfo {
  provider: string;
  id: string;
  name: string;
  reasoning: boolean;
  contextWindow: number | null;
  costInput: number | null;
  costOutput: number | null;
}

export type HostKind = "github" | "gitlab" | "azure";

export interface HostAccount {
  id: Id;
  kind: HostKind;
  label: string;
  baseUrl: string;
  apiUrl: string;
  username: string;
}

export interface HostAccountInput {
  id: Id | null;
  kind: HostKind;
  label: string;
  baseUrl: string;
  apiUrl: string | null;
  token: string | null;
}

export type RepoKind = "local" | "remote";

export interface RepoSettings {
  roles: RoleModelOverrides;
  branchPattern: string | null;
  validationCommands: string[];
  allowlist: string[];
  resources: Resources | null;
  reviewMaxPasses: number | null;
}

export interface Repo {
  id: Id;
  name: string;
  kind: RepoKind;
  localPath: string | null;
  remoteUrl: string | null;
  hostAccountId: Id | null;
  defaultBranch: string;
  settings: RepoSettings;
  createdAt: string;
}

export interface AddRepoInput {
  kind: RepoKind;
  localPath: string | null;
  remoteUrl: string | null;
  hostAccountId: Id | null;
  name: string | null;
}

export interface BranchList {
  defaultBranch: string;
  branches: string[];
}

export type RunStatus =
  | "planning"
  | "awaiting_plan_review"
  | "implementing"
  | "reviewing"
  | "awaiting_change_review"
  | "writing_pr"
  | "awaiting_pr_approval"
  | "pushing"
  | "completed"
  | "failed"
  | "abandoned";

export type ChangeType = "feature" | "bug" | "tc";

export interface RunPromptOverrides {
  planner: string | null;
  implementer: string | null;
  reviewer: string | null;
  prWriter: string | null;
}

export interface RunOverrides {
  roles: RoleModelOverrides;
  prompts: RunPromptOverrides;
  reviewMaxPasses: number | null;
  stages: RunStages;
  credentialsAccountId: Id | null;
}

export interface RunStages {
  planner: boolean;
  reviewer: boolean;
  pullRequest: boolean;
}

export interface CreateRunInput {
  repoId: Id;
  prompt: string;
  title: string | null;
  baseBranch: string;
  changeType: ChangeType;
  overrides: RunOverrides;
}

export interface Usage {
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  cost: number;
}

export interface Run {
  id: RunId;
  repoId: Id;
  repoName: string;
  title: string;
  prompt: string;
  status: RunStatus;
  baseBranch: string;
  baseSha: string | null;
  branch: string;
  changeType: ChangeType;
  workspacePath: string | null;
  overrides: RunOverrides;
  reviewPass: number;
  prTitle: string | null;
  prBody: string | null;
  prDraft: boolean;
  prUrl: string | null;
  error: string | null;
  usage: Usage;
  createdAt: string;
  updatedAt: string;
}

export type StageKind = "prepare" | "planner" | "implementer" | "reviewer" | "pr_writer" | "push";
export type StageStatus = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export interface Stage {
  id: Id;
  runId: RunId;
  kind: StageKind;
  iteration: number;
  status: StageStatus;
  model: string | null;
  thinking: string | null;
  startSha: string | null;
  endSha: string | null;
  usage: Usage;
  error: string | null;
  startedAt: string | null;
  finishedAt: string | null;
}

export type PlanAuthor = "planner" | "user";

export interface PlanVersion {
  id: Id;
  runId: RunId;
  version: number;
  content: string;
  author: PlanAuthor;
  feedback: string | null;
  createdAt: string;
}

export type Severity = "nit" | "minor" | "major" | "critical";
export type FindingStatus = "fixed" | "dismissed" | "open";

export interface Finding {
  id: Id;
  runId: RunId;
  stageId: Id;
  pass: number;
  severity: Severity;
  file: string | null;
  line: number | null;
  title: string;
  description: string;
  status: FindingStatus;
  reason: string | null;
}

export interface ValidationResult {
  id: Id;
  runId: RunId;
  stageId: Id;
  command: string;
  source: "configured" | "agent";
  exitCode: number;
  ok: boolean;
  output: string;
  createdAt: string;
}

export type FeedbackTarget = "planner" | "implementer";
export type DiffSide = "old" | "new";

export interface LineComment {
  file: string;
  line: number;
  side: DiffSide;
  body: string;
}

export interface ChangeFeedbackInput {
  target: FeedbackTarget;
  summary: string;
  comments: LineComment[];
}

export interface ChangeFeedback extends ChangeFeedbackInput {
  id: Id;
  runId: RunId;
  round: number;
  createdAt: string;
}

export interface RunDetail {
  run: Run;
  stages: Stage[];
  planVersions: PlanVersion[];
  findings: Finding[];
  validations: ValidationResult[];
  feedback: ChangeFeedback[];
}

export type FileChange = "added" | "modified" | "deleted" | "renamed";
export type DiffLineKind = "context" | "add" | "del";

export interface DiffLine {
  kind: DiffLineKind;
  oldNo: number | null;
  newNo: number | null;
  text: string;
}

export interface DiffHunk {
  header: string;
  lines: DiffLine[];
}

export interface FileDiff {
  path: string;
  oldPath: string | null;
  change: FileChange;
  binary: boolean;
  hunks: DiffHunk[];
}

export type StageEventBody =
  | { kind: "text_delta"; delta: string }
  | { kind: "thinking_delta"; delta: string }
  | { kind: "assistant_text"; text: string }
  | { kind: "tool_start"; toolCallId: string; toolName: string; args: unknown }
  | { kind: "tool_end"; toolCallId: string; toolName: string; isError: boolean; durationMs: number | null; output: string }
  | { kind: "log"; level: string; message: string }
  | { kind: "usage"; usage: Usage };

/** `seq` is unique and increasing across all events; within a stage events arrive in `seq` order. */
export type StageEvent = { seq: number; runId: RunId; stageId: Id; ts: string } & StageEventBody;

export interface StagePartial {
  seq: number;
  text: string;
  thinking: string;
}

export interface DockerStatus {
  available: boolean;
  version: string | null;
  error: string | null;
}

export interface PruneReport {
  imagesRemoved: number;
  bytesReclaimed: number;
}

export const EVENTS = {
  runUpdated: "run-updated",
  stageEvent: "stage-event",
} as const;
