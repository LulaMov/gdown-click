import {
  BellRing,
  CheckCircle2,
  FolderOpen,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  X,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { Messages } from "../i18n";
import {
  openPrivacySettings,
  permissionsStatus,
  pickFolder,
  probeBrowserCookies,
  requestNotificationPermission,
  revealAppBundle,
  runSetup,
  sendTestNotification,
  setupStatus,
  updateConfig,
} from "../lib/tauri";
import type {
  AccessState,
  Config,
  FdaState,
  GdownInfo,
  Lang,
  NotifyPermission,
  PermissionsReport,
  Snapshot,
} from "../types";

interface SettingsModalProps {
  config: Config;
  gdown: GdownInfo;
  lang: Lang;
  t: Messages;
  onChangeLang: (lang: Lang) => void;
  onSaved: (snap: Snapshot) => void;
  onClose: () => void;
}

type SettingsTab = "general" | "downloads" | "permissions" | "advanced";

function accessLabel(access: AccessState, t: Messages): string {
  switch (access) {
    case "accessible":
      return t.permissions.statusGranted;
    case "blocked":
      return t.permissions.statusDenied;
    case "not_installed":
      return t.permissions.statusNotInstalled;
    default:
      return t.permissions.statusUnknown;
  }
}

function fdaLabel(state: FdaState, t: Messages): string {
  switch (state) {
    case "granted":
      return t.permissions.statusGranted;
    case "denied":
      return t.permissions.statusDenied;
    case "not_applicable":
      return t.permissions.statusNotApplicable;
    default:
      return t.permissions.statusUnknown;
  }
}

function notifyLabel(state: NotifyPermission, t: Messages): string {
  switch (state) {
    case "granted":
      return t.permissions.notificationsGranted;
    case "denied":
      return t.permissions.notificationsDenied;
    case "needs_bundle":
      return t.permissions.notificationsNeedsBundle;
    case "unsupported":
      return t.permissions.statusNotApplicable;
    default:
      return t.permissions.notificationsNotDetermined;
  }
}

/// Green when readable, red when macOS refused, grey when there is nothing to read.
function statusTone(ok: boolean, blocked: boolean): string {
  if (blocked) return "text-rose-600 dark:text-rose-400";
  if (ok) return "text-emerald-600 dark:text-emerald-400";
  return "text-neutral-500 dark:text-neutral-400";
}

export function SettingsModal({
  config,
  gdown,
  lang,
  t,
  onChangeLang,
  onSaved,
  onClose,
}: SettingsModalProps) {
  const [tab, setTab] = useState<SettingsTab>("general");
  const [destination, setDestination] = useState(config.destination);
  const [localLang, setLocalLang] = useState<Lang>(lang);
  const [focusOnRequest, setFocusOnRequest] = useState(config.focus_on_request);
  const [autoResume, setAutoResume] = useState(config.auto_resume);
  const [tries, setTries] = useState(config.tries);
  const [waitSecs, setWaitSecs] = useState(config.wait_secs);
  const [timeout, setTimeoutVal] = useState(config.timeout);
  const [cookiesBrowser, setCookiesBrowser] = useState(
    config.cookies_from_browser || "brave"
  );
  const [gdownPath, setGdownPath] = useState(config.gdown_path);
  const [port, setPort] = useState(config.port);
  const [notifyOnFinish, setNotifyOnFinish] = useState(config.notifications);
  const [saving, setSaving] = useState(false);

  const [report, setReport] = useState<PermissionsReport | null>(null);
  const [reportBusy, setReportBusy] = useState(false);
  const [reportError, setReportError] = useState<string | null>(null);
  const [permissionNote, setPermissionNote] = useState<string | null>(null);
  const [cookieResult, setCookieResult] = useState<{ ok: boolean; text: string } | null>(null);
  const [cookieBusy, setCookieBusy] = useState(false);
  const [repairBusy, setRepairBusy] = useState(false);
  const [repairMessage, setRepairMessage] = useState<string | null>(null);

  const loadPermissions = useCallback(async () => {
    setReportBusy(true);
    setReportError(null);
    try {
      // The probe itself is what makes macOS raise the "access data from other apps" dialog.
      setReport(await permissionsStatus());
    } catch (err) {
      setReportError(String(err));
    } finally {
      setReportBusy(false);
    }
  }, []);

  useEffect(() => {
    if (tab === "permissions") void loadPermissions();
  }, [tab, loadPermissions]);

  async function handleRequestNotifications() {
    try {
      await requestNotificationPermission();
      await loadPermissions();
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function handleTestNotification() {
    try {
      await sendTestNotification();
      setPermissionNote(t.permissions.testSent);
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function handleOpenPane(pane: "fda" | "app_data" | "notifications") {
    try {
      await openPrivacySettings(pane);
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function handleRevealApp() {
    try {
      await revealAppBundle();
    } catch (err) {
      setReportError(String(err));
    }
  }

  async function handleRepair() {
    if (repairBusy) return;
    setRepairBusy(true);
    setRepairMessage(null);
    try {
      await runSetup(true);
      // o comando só dispara o trabalho em background: acompanha até terminar
      for (let i = 0; i < 90; i += 1) {
        await new Promise((resolve) => setTimeout(resolve, 700));
        const status = await setupStatus();
        if (!status.running) {
          setRepairMessage(status.ready ? status.version : status.error);
          break;
        }
      }
    } catch (err) {
      setRepairMessage(String(err));
    } finally {
      setRepairBusy(false);
    }
  }

  async function handleProbeCookies() {
    const browser = (config.cookies_from_browser || "brave").trim() || "brave";
    setCookieBusy(true);
    setCookieResult(null);
    try {
      const probe = await probeBrowserCookies(browser);
      setCookieResult({
        ok: probe.ok,
        text: probe.ok
          ? t.permissions.testOk(probe.browser, probe.count)
          : t.permissions.testFailed(probe.browser, probe.detail ?? ""),
      });
    } catch (err) {
      setCookieResult({ ok: false, text: String(err) });
    } finally {
      setCookieBusy(false);
    }
  }

  async function handleChooseFolder() {
    const picked = await pickFolder(destination);
    if (picked) setDestination(picked);
  }

  async function handleSave() {
    if (saving) return;
    setSaving(true);
    try {
      if (localLang !== lang) {
        onChangeLang(localLang);
      }
      const snap = await updateConfig({
        destination: destination.trim() || config.destination,
        focus_on_request: focusOnRequest,
        auto_resume: autoResume,
        tries: Math.max(1, Number(tries) || 8),
        wait_secs: Math.max(1, Number(waitSecs) || 10),
        timeout: Math.max(5, Number(timeout) || 120),
        cookies_from_browser: cookiesBrowser,
        gdown_path: gdownPath.trim(),
        port: Math.max(1024, Math.min(65535, Number(port) || 8765)),
        notifications: notifyOnFinish,
      });
      onSaved(snap);
      onClose();
    } finally {
      setSaving(false);
    }
  }

  const tabs: Array<{ key: SettingsTab; label: string }> = [
    { key: "general", label: t.settingsModal.tabs.general },
    { key: "downloads", label: t.settingsModal.tabs.downloads },
    { key: "permissions", label: t.settingsModal.tabs.permissions },
    { key: "advanced", label: t.settingsModal.tabs.advanced },
  ];

  const smallBtn =
    "h-6 px-2 rounded-md text-[11px] font-medium inline-flex items-center gap-1 bg-black/[0.05] dark:bg-white/[0.08] border border-black/10 dark:border-white/12 text-neutral-700 dark:text-neutral-200 hover:bg-black/[0.09] dark:hover:bg-white/[0.13] disabled:opacity-45";

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/35 backdrop-blur-[2px] p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-lg rounded-xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden">
        <div className="px-5 pt-3.5 pb-3 border-b border-black/[0.08] dark:border-white/[0.08] space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-[14px] font-semibold text-neutral-900 dark:text-neutral-100">
              {t.settingsModal.title}
            </h2>
            <button
              type="button"
              onClick={onClose}
              className="p-1 rounded-md text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-200 hover:bg-black/5 dark:hover:bg-white/10"
            >
              <X className="w-4 h-4" />
            </button>
          </div>

          <div className="grid grid-cols-4 p-0.5 rounded-lg bg-black/[0.06] dark:bg-white/[0.08]">
            {tabs.map((item) => (
              <button
                key={item.key}
                type="button"
                onClick={() => setTab(item.key)}
                className={`py-1 rounded-md text-[12px] font-medium transition-colors ${
                  tab === item.key
                    ? "bg-white dark:bg-[#3a3a3d] text-neutral-900 dark:text-white shadow-xs"
                    : "text-neutral-600 dark:text-neutral-300 hover:text-neutral-900 dark:hover:text-white"
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>
        </div>

        <div className="p-5 space-y-4 min-h-[220px] max-h-[62vh] overflow-y-auto">
          {tab === "general" && (
            <>
              <div>
                <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
                  {t.settingsModal.defaultDest}
                </label>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={destination}
                    onChange={(e) => setDestination(e.target.value)}
                    className="flex-1 h-8 rounded-lg px-2.5 text-[12.5px] font-mono bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 focus:outline-none focus:ring-2 focus:ring-[#007aff]/40"
                  />
                  <button
                    type="button"
                    onClick={() => void handleChooseFolder()}
                    className="h-8 px-2.5 rounded-lg text-[12px] font-medium flex items-center gap-1.5 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.13] border border-black/10 dark:border-white/12 text-neutral-800 dark:text-neutral-100 shrink-0"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                    {t.settingsModal.choose}
                  </button>
                </div>
              </div>

              <div>
                <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
                  {t.settingsModal.language}
                </label>
                <select
                  value={localLang}
                  onChange={(e) => setLocalLang(e.target.value as Lang)}
                  className="w-full h-8 px-2.5 rounded-lg text-[12.5px] bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 focus:outline-none"
                >
                  <option value="en">{t.settingsModal.langEn}</option>
                  <option value="pt">{t.settingsModal.langPt}</option>
                </select>
              </div>

              <label className="flex items-start gap-2.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={focusOnRequest}
                  onChange={(e) => setFocusOnRequest(e.target.checked)}
                  className="mt-0.5 rounded accent-[#007aff]"
                />
                <div>
                  <div className="text-[12.5px] font-medium text-neutral-800 dark:text-neutral-200">
                    {t.settingsModal.focusOnRequest}
                  </div>
                  <div className="text-[11px] text-neutral-500 dark:text-neutral-400">
                    {t.settingsModal.focusHint}
                  </div>
                </div>
              </label>

              <label className="flex items-start gap-2.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={autoResume}
                  onChange={(e) => setAutoResume(e.target.checked)}
                  className="mt-0.5 rounded accent-[#007aff]"
                />
                <div>
                  <div className="text-[12.5px] font-medium text-neutral-800 dark:text-neutral-200">
                    {t.settingsModal.autoResume}
                  </div>
                  <div className="text-[11px] text-neutral-500 dark:text-neutral-400">
                    {t.settingsModal.autoResumeHint}
                  </div>
                </div>
              </label>
            </>
          )}

          {tab === "downloads" && (
            <>
              <div className="grid grid-cols-3 gap-3">
                <div>
                  <label className="block text-[11.5px] font-medium text-neutral-700 dark:text-neutral-300 mb-1">
                    {t.settingsModal.tries}
                  </label>
                  <input
                    type="number"
                    min={1}
                    max={100}
                    value={tries}
                    onChange={(e) => setTries(Number(e.target.value))}
                    className="w-full h-8 rounded-lg px-2.5 text-[12.5px] tabular-nums bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100"
                  />
                </div>
                <div>
                  <label className="block text-[11.5px] font-medium text-neutral-700 dark:text-neutral-300 mb-1">
                    {t.settingsModal.waitSecs}
                  </label>
                  <input
                    type="number"
                    min={1}
                    max={600}
                    value={waitSecs}
                    onChange={(e) => setWaitSecs(Number(e.target.value))}
                    className="w-full h-8 rounded-lg px-2.5 text-[12.5px] tabular-nums bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100"
                  />
                </div>
                <div>
                  <label className="block text-[11.5px] font-medium text-neutral-700 dark:text-neutral-300 mb-1">
                    {t.settingsModal.timeoutSecs}
                  </label>
                  <input
                    type="number"
                    min={5}
                    max={3600}
                    value={timeout}
                    onChange={(e) => setTimeoutVal(Number(e.target.value))}
                    className="w-full h-8 rounded-lg px-2.5 text-[12.5px] tabular-nums bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100"
                  />
                </div>
              </div>

              <div>
                <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
                  {t.settingsModal.defaultBrowser}
                </label>
                <select
                  value={cookiesBrowser}
                  onChange={(e) => setCookiesBrowser(e.target.value)}
                  className="w-full h-8 px-2.5 rounded-lg text-[12.5px] bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100"
                >
                  <option value="brave">Brave</option>
                  <option value="chrome">Chrome</option>
                  <option value="chromium">Chromium</option>
                  {typeof navigator !== "undefined" && navigator.userAgent.includes("Mac") && (
                    <option value="safari">Safari</option>
                  )}
                  <option value="firefox">Firefox</option>
                  <option value="">—</option>
                </select>
              </div>

              <label className="flex items-start gap-2.5 cursor-pointer">
                <input
                  type="checkbox"
                  checked={notifyOnFinish}
                  onChange={(e) => setNotifyOnFinish(e.target.checked)}
                  className="mt-0.5 rounded accent-[#007aff]"
                />
                <div>
                  <div className="text-[12.5px] font-medium text-neutral-800 dark:text-neutral-200">
                    {t.settingsModal.notificationsOn}
                  </div>
                  <div className="text-[11px] text-neutral-500 dark:text-neutral-400">
                    {t.settingsModal.notificationsHint}
                  </div>
                </div>
              </label>
            </>
          )}

          {tab === "permissions" && (
            <div className="space-y-3">
              <p className="text-[11.5px] leading-relaxed text-neutral-500 dark:text-neutral-400">
                {t.permissions.intro}
              </p>

              <div className="rounded-lg border border-black/[0.09] dark:border-white/[0.10] overflow-hidden">
                <div className="flex items-center justify-between gap-2 px-3 py-2 bg-black/[0.03] dark:bg-white/[0.04]">
                  <div className="flex items-center gap-1.5 text-[12px] font-semibold text-neutral-800 dark:text-neutral-100">
                    {report?.full_disk_access === "denied" ? (
                      <ShieldAlert className="w-3.5 h-3.5 text-rose-500" />
                    ) : (
                      <ShieldCheck className="w-3.5 h-3.5 text-emerald-500" />
                    )}
                    {t.permissions.browserAccess}
                  </div>
                  <button
                    type="button"
                    onClick={() => void loadPermissions()}
                    disabled={reportBusy}
                    className={smallBtn}
                  >
                    <RefreshCw className={`w-3 h-3 ${reportBusy ? "animate-spin" : ""}`} />
                    {t.permissions.refresh}
                  </button>
                </div>

                {reportError && (
                  <p className="px-3 py-2 text-[11px] text-rose-600 dark:text-rose-400">
                    {reportError}
                  </p>
                )}

                {report ? (
                  <div className="divide-y divide-black/[0.06] dark:divide-white/[0.07]">
                    {report.platform === "macos" && (
                      <div className="px-3 py-2 flex items-center justify-between gap-2">
                        <span className="text-[12px] text-neutral-800 dark:text-neutral-200">
                          {t.permissions.fullDiskAccess}
                        </span>
                        <span
                          className={`text-[11px] font-medium ${statusTone(
                            report.full_disk_access === "granted",
                            report.full_disk_access === "denied"
                          )}`}
                        >
                          {fdaLabel(report.full_disk_access, t)}
                        </span>
                      </div>
                    )}

                    {report.browsers
                      .filter(
                        (b) =>
                          b.access !== "not_installed" ||
                          b.id === config.cookies_from_browser
                      )
                      .map((b) => {
                        const blocked =
                          b.access === "blocked" || b.cookies_db_access === "blocked";
                        return (
                          <div key={b.id} className="px-3 py-2">
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-[12px] font-medium text-neutral-800 dark:text-neutral-200">
                                {b.name}
                                {b.profile && (
                                  <span className="ml-1 font-normal text-neutral-400">
                                    · {t.permissions.profile(b.profile)}
                                  </span>
                                )}
                              </span>
                              <span
                                className={`text-[11px] font-medium ${statusTone(
                                  b.cookies_db_access === "accessible",
                                  blocked
                                )}`}
                              >
                                {accessLabel(
                                  b.access === "blocked" ? "blocked" : b.cookies_db_access,
                                  t
                                )}
                              </span>
                            </div>
                            <p className="mt-0.5 text-[10.5px] font-mono truncate text-neutral-400 dark:text-neutral-500">
                              {b.cookies_db ?? b.path}
                            </p>
                          </div>
                        );
                      })}
                  </div>
                ) : (
                  <p className="px-3 py-3 text-[11.5px] text-neutral-500 dark:text-neutral-400">
                    {reportBusy ? "…" : t.permissions.statusUnknown}
                  </p>
                )}

                <div className="flex flex-wrap items-center gap-1.5 px-3 py-2 border-t border-black/[0.06] dark:border-white/[0.07]">
                  <button
                    type="button"
                    onClick={() => void handleProbeCookies()}
                    disabled={cookieBusy}
                    className={smallBtn}
                  >
                    <RefreshCw className={`w-3 h-3 ${cookieBusy ? "animate-spin" : ""}`} />
                    {cookieBusy ? t.permissions.testRunning : t.permissions.testCookies}
                  </button>
                  {report?.platform === "macos" && (
                    <>
                      <button
                        type="button"
                        onClick={() => void handleOpenPane("fda")}
                        className={smallBtn}
                      >
                        {t.permissions.openFullDisk}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleOpenPane("app_data")}
                        className={smallBtn}
                      >
                        {t.permissions.openAppData}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleRevealApp()}
                        className={smallBtn}
                      >
                        <FolderOpen className="w-3 h-3" />
                        {t.permissions.revealApp}
                      </button>
                    </>
                  )}
                </div>
                {cookieResult && (
                  <p
                    className={`px-3 pb-2 text-[11px] ${
                      cookieResult.ok
                        ? "text-emerald-600 dark:text-emerald-400"
                        : "text-rose-600 dark:text-rose-400"
                    }`}
                  >
                    {cookieResult.text}
                  </p>
                )}
              </div>

              <p className="text-[11px] leading-relaxed text-neutral-500 dark:text-neutral-400">
                {t.permissions.hint}
              </p>
              <p className="text-[11px] leading-relaxed text-neutral-500 dark:text-neutral-400">
                {t.permissions.extensionHint}
              </p>

              <div className="rounded-lg border border-black/[0.09] dark:border-white/[0.10] overflow-hidden">
                <div className="flex items-center justify-between gap-2 px-3 py-2 bg-black/[0.03] dark:bg-white/[0.04]">
                  <div className="flex items-center gap-1.5 text-[12px] font-semibold text-neutral-800 dark:text-neutral-100">
                    <BellRing className="w-3.5 h-3.5 text-[#007aff]" />
                    {t.permissions.notificationsTitle}
                  </div>
                  {report && (
                    <span className="text-[11px] font-medium text-neutral-600 dark:text-neutral-300">
                      {notifyLabel(report.notifications, t)}
                    </span>
                  )}
                </div>
                <div className="flex flex-wrap items-center gap-1.5 px-3 py-2">
                  <button
                    type="button"
                    onClick={() => void handleRequestNotifications()}
                    disabled={!!report && report.notifications === "needs_bundle"}
                    className={smallBtn}
                  >
                    {t.permissions.requestNotifications}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleTestNotification()}
                    disabled={
                      !report ||
                      report.notifications !== "granted" ||
                      !report.bundled
                    }
                    className={smallBtn}
                  >
                    {report?.notifications === "granted" ? (
                      <CheckCircle2 className="w-3 h-3" />
                    ) : (
                      <XCircle className="w-3 h-3" />
                    )}
                    {t.permissions.sendTest}
                  </button>
                  {report?.platform === "macos" && (
                    <button
                      type="button"
                      onClick={() => void handleOpenPane("notifications")}
                      className={smallBtn}
                    >
                      {t.permissions.openNotificationSettings}
                    </button>
                  )}
                  {permissionNote && (
                    <span className="text-[11px] text-emerald-600 dark:text-emerald-400">
                      {permissionNote}
                    </span>
                  )}
                </div>
              </div>
            </div>
          )}

          {tab === "advanced" && (
            <>
              <div>
                <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
                  {t.settingsModal.gdownPath}
                </label>
                <input
                  type="text"
                  value={gdownPath}
                  onChange={(e) => setGdownPath(e.target.value)}
                  placeholder={t.settingsModal.gdownAutoPlaceholder}
                  className="w-full h-8 rounded-lg px-2.5 text-[12px] font-mono bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 placeholder:text-neutral-400"
                />
                {gdown.path && (
                  <p className="mt-1.5 text-[11px] font-mono text-neutral-500 dark:text-neutral-400 break-all">
                    {t.settingsModal.gdownDetected(
                      gdown.path,
                      gdown.version ?? "?"
                    )}
                  </p>
                )}
              </div>

              <div>
                <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
                  {t.settingsModal.port}
                </label>
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={port}
                  onChange={(e) => setPort(Number(e.target.value))}
                  className="w-32 h-8 rounded-lg px-2.5 text-[12.5px] tabular-nums bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100"
                />
                <p className="mt-1 text-[11px] text-neutral-500 dark:text-neutral-400">
                  {t.settingsModal.portHint}
                </p>
              </div>

              <div className="pt-1 border-t border-black/[0.07] dark:border-white/[0.07]">
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <div className="text-[12.5px] font-medium text-neutral-800 dark:text-neutral-200">
                      {t.setup.repair}
                    </div>
                    <p className="mt-0.5 text-[11px] text-neutral-500 dark:text-neutral-400">
                      {t.setup.repairHint}
                    </p>
                    {repairMessage && (
                      <p className="mt-1 text-[10.5px] font-mono text-neutral-500 dark:text-neutral-400 break-all">
                        {repairMessage}
                      </p>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleRepair()}
                    disabled={repairBusy}
                    className={smallBtn}
                  >
                    <RefreshCw className={`w-3 h-3 ${repairBusy ? "animate-spin" : ""}`} />
                    {repairBusy ? t.setup.repairing : t.setup.repair}
                  </button>
                </div>
              </div>
            </>
          )}
        </div>

        <div className="px-5 py-3 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-7 px-3 rounded-md text-[12.5px] font-medium text-neutral-700 dark:text-neutral-200 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] border border-black/10 dark:border-white/10"
          >
            {t.settingsModal.cancel}
          </button>
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleSave()}
            className="h-7 px-3.5 rounded-md text-[12.5px] font-medium text-white bg-[#007aff] hover:bg-[#0066d6] disabled:opacity-45 shadow-xs"
          >
            {t.settingsModal.save}
          </button>
        </div>
      </div>
    </div>
  );
}
