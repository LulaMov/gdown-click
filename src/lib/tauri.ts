import { invoke } from "@tauri-apps/api/core";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import type {
  AnswerResult,
  ConfigPatch,
  CreateJobsPayload,
  CreateJobsResult,
  Job,
  JobAction,
  Lang,
  NotifyPermission,
  PermissionsReport,
  SetupStatus,
  Snapshot,
  UnifiedLogLine,
} from "../types";

export function getState(): Promise<Snapshot> {
  return invoke<Snapshot>("get_state");
}

export function createJobs(payload: CreateJobsPayload): Promise<CreateJobsResult> {
  return invoke<CreateJobsResult>("create_jobs", { payload });
}

export function jobAction(jobId: string, action: JobAction): Promise<Job | null> {
  return invoke<Job | null>("job_action", { jobId, action });
}

export function clearFinished(): Promise<number> {
  return invoke<number>("clear_finished");
}

export function answerRequest(
  id: string,
  accept: boolean,
  dest?: string | null
): Promise<AnswerResult> {
  return invoke<AnswerResult>("answer_request", {
    id,
    accept,
    dest: dest ?? null,
  });
}

export function getJobLog(jobId: string): Promise<string> {
  return invoke<string>("get_job_log", { jobId });
}

export function getUnifiedLog(): Promise<UnifiedLogLine[]> {
  return invoke<UnifiedLogLine[]>("get_unified_log");
}

export function clearUnifiedLog(): Promise<void> {
  return invoke<void>("clear_unified_log");
}

export function updateConfig(patch: ConfigPatch): Promise<Snapshot> {
  return invoke<Snapshot>("update_config", { patch });
}

export function pickFolder(defaultPath?: string | null): Promise<string | null> {
  return invoke<string | null>("pick_folder", {
    defaultPath: defaultPath ?? null,
  });
}

export function openJobFolder(jobId: string): Promise<void> {
  return invoke<void>("open_job_folder", { jobId });
}

export function openPath(path: string): Promise<void> {
  return invoke<void>("open_path", { path });
}

export function setLanguage(lang: Lang): Promise<void> {
  return invoke<void>("set_language", { lang });
}

export function permissionsStatus(): Promise<PermissionsReport> {
  return invoke<PermissionsReport>("permissions_status");
}

export async function openPrivacySettings(
  pane: "fda" | "app_data" | "notifications"
): Promise<void> {
  await invoke("open_privacy_settings", { pane });
}

export async function revealAppBundle(): Promise<void> {
  await invoke("reveal_app_bundle");
}

export async function requestNotificationPermission(): Promise<NotificationPermissionState> {
  return invoke<NotificationPermissionState>("request_notification_permission");
}

export async function sendTestNotification(): Promise<void> {
  await invoke("send_test_notification");
}

export interface BrowserCookieProbe {
  browser: string;
  ok: boolean;
  count: number;
  detail: string | null;
}

export function probeBrowserCookies(browser: string): Promise<BrowserCookieProbe> {
  return invoke<BrowserCookieProbe>("probe_browser_cookies", { browser });
}

export function setupStatus(): Promise<SetupStatus> {
  return invoke<SetupStatus>("setup_status");
}

export async function runSetup(force = false): Promise<SetupStatus> {
  return invoke<SetupStatus>("run_setup", { force });
}

type NotificationPermissionState = Exclude<NotifyPermission, "unsupported">;

export async function readClipboardText(): Promise<string> {
  try {
    return (await readText()) ?? "";
  } catch {
    if (navigator.clipboard?.readText) {
      try {
        return (await navigator.clipboard.readText()) ?? "";
      } catch {
        return "";
      }
    }
    return "";
  }
}

export async function writeClipboardText(text: string): Promise<void> {
  try {
    await writeText(text);
  } catch {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
    }
  }
}
