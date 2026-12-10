export type DriveKind = "folder" | "file";

export type JobStatus =
  | "queued"
  | "running"
  | "paused"
  | "waiting"
  | "done"
  | "error"
  | "canceled"
  | "interrupted";

export type JobAction = "pause" | "resume" | "restart" | "cancel" | "remove";

export type FilterKey = "all" | "active" | "done" | "error";

export type Lang = "en" | "pt";

export interface Config {
  destination: string;
  tries: number;
  wait_secs: number;
  timeout: number;
  gdown_path: string;
  port: number;
  recent: string[];
  focus_on_request: boolean;
  auto_resume: boolean;
  cookies_from_browser: string;
  notifications: boolean;
  onboarded: boolean;
}

export interface ConfigPatch {
  destination?: string;
  tries?: number;
  wait_secs?: number;
  timeout?: number;
  gdown_path?: string;
  port?: number;
  focus_on_request?: boolean;
  auto_resume?: boolean;
  cookies_from_browser?: string;
  notifications?: boolean;
  onboarded?: boolean;
}

export interface Job {
  id: string;
  url: string;
  private: boolean;
  name: string;
  dest: string;
  mode: DriveKind;
  status: JobStatus;
  phase: string;
  created_at: number;
  started_at: number | null;
  finished_at: number | null;
  attempts: number;
  tries: number;
  total_files: number | null;
  done_files: number;
  file_percent: number | null;
  percent: number;
  speed: string | null;
  eta: string | null;
  downloaded: string | null;
  downloaded_bytes: number;
  total_bytes: number | null;
  remaining_bytes: number | null;
  total_bytes_estimated: boolean;
  current_file: string | null;
  resolved_path: string | null;
  log_path: string;
  cookie_file: string | null;
  cookies_from_browser: string | null;
  error: string | null;
  pid: number | null;
  paused: boolean;
  tracking: string | null;
}

export interface JobView extends Job {
  status_label: string;
}

export interface PendingRequestPublic {
  id: string;
  url: string;
  title: string | null;
  kind: DriveKind;
  created_at: number;
  dest: string;
  cookie_count: number;
}

export interface Notice {
  id: string;
  text: string;
  error: boolean;
  created_at: number;
}

export interface UnifiedLogLine {
  seq: number;
  ts: number;
  job_id: string;
  job_name: string;
  text: string;
  is_progress: boolean;
}

export interface GdownInfo {
  path: string | null;
  version: string | null;
}

export interface Snapshot {
  app: string;
  version: string;
  notices: Notice[];
  config: Config;
  gdown: GdownInfo;
  jobs: JobView[];
  pending: PendingRequestPublic[];
  counts: Record<string, number>;
  log_seq: number;
  last_log: UnifiedLogLine | null;
}

export interface CreateJobsPayload {
  urls: string[];
  dest?: string | null;
  title?: string | null;
  use_shared_cookies: boolean;
  cookies_from_browser?: string | null;
}

export interface CreateJobsResult {
  created: string[];
  duplicates: string[];
  errors: string[];
}

export interface AnswerResult {
  ok: boolean;
  ignored: boolean;
  job_id: string | null;
  duplicate: boolean;
}

/// macOS privacy probe results (Settings → Permissions).
export type AccessState = "accessible" | "blocked" | "not_installed" | "unknown";
export type FdaState = "granted" | "denied" | "unknown" | "not_applicable";
export type NotifyPermission =
  | "granted"
  | "denied"
  | "not_determined"
  | "needs_bundle"
  | "unsupported";

export interface BrowserAccess {
  id: string;
  name: string;
  path: string;
  access: AccessState;
  profile: string | null;
  cookies_db: string | null;
  cookies_db_access: AccessState;
}

export interface PermissionsReport {
  platform: string;
  bundled: boolean;
  app_bundle: string | null;
  full_disk_access: FdaState;
  browsers: BrowserAccess[];
  notifications: NotifyPermission;
}

/// Bootstrap do gdown no primeiro uso (runtime embutido no .app).
export interface SetupStatus {
  ready: boolean;
  running: boolean;
  phase: string;
  lines: string[];
  error: string | null;
  warnings: string[];
  gdown: string | null;
  version: string | null;
  venv: string;
}
