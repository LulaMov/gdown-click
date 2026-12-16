import { AlertCircle, CloudDownload, Copy, FolderOpen, Pause, Play, RotateCcw, ScrollText, Trash2, X } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useState, type MouseEvent } from "react";
import { ExtensionRequestSheet } from "./components/ExtensionRequestSheet";
import { JobRow } from "./components/JobRow";
import { LogSheet } from "./components/LogSheet";
import { NewDownloadSheet } from "./components/NewDownloadSheet";
import { PermissionsOnboarding } from "./components/PermissionsOnboarding";
import { SettingsModal } from "./components/SettingsModal";
import { SetupModal } from "./components/SetupModal";
import { Sidebar } from "./components/Sidebar";
import { Toolbar } from "./components/Toolbar";
import { UnifiedLogBar } from "./components/UnifiedLogBar";
import { useAppState } from "./hooks/useAppState";
import { getMessages } from "./i18n";
import {
  clearFinished,
  jobAction,
  openJobFolder,
  readClipboardText,
  runSetup,
  setupStatus,
  writeClipboardText,
} from "./lib/tauri";
import type { FilterKey, JobAction, JobView, SetupStatus } from "./types";

interface ToastState {
  text: string;
  error: boolean;
}

interface ContextMenuState {
  x: number;
  y: number;
  job: JobView;
}

function isDriveLike(text: string): boolean {
  const trimmed = text.trim();
  return (
    /drive\.google\.com|docs\.google\.com/i.test(trimmed) ||
    /^[-_A-Za-z0-9]{20,}$/.test(trimmed)
  );
}

export default function App() {
  const [filter, setFilter] = useState<FilterKey>("all");
  const [search, setSearch] = useState("");
  const [newSheetInitial, setNewSheetInitial] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [logJobId, setLogJobId] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);

  const showToast = useCallback((text: string, error = false) => {
    setToast({ text, error });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const handlePastedText = useCallback(
    (text: string, langHint?: "en" | "pt") => {
      const msgs = getMessages(langHint ?? "en");
      const trimmed = text.trim();
      if (!trimmed) {
        showToast(msgs.toasts.clipboardEmpty, true);
        return;
      }
      const lines = trimmed
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter(isDriveLike);
      if (lines.length === 0) {
        showToast(msgs.toasts.clipboardNoDriveLink, true);
        return;
      }
      setNewSheetInitial(lines.join("\n"));
    },
    [showToast]
  );

  const { snapshot, setSnapshot, lang, changeLang, refresh } = useAppState({
    onMenuNewDownload: () => setNewSheetInitial(""),
    onMenuOpenSettings: () => setSettingsOpen(true),
    onMenuPasteLink: (txt) => handlePastedText(txt, lang),
  });

  const t = useMemo(() => getMessages(lang), [lang]);

  // Bootstrap do gdown: o app cria o próprio venv no primeiro uso (runtime embutido).
  const [setup, setSetup] = useState<SetupStatus | null>(null);
  useEffect(() => {
    let alive = true;
    void setupStatus()
      .then((status) => {
        if (alive) setSetup(status);
      })
      .catch(() => {});
    const unlisten = listen<SetupStatus>("setup-update", (event) => {
      if (alive) setSetup(event.payload);
    });
    return () => {
      alive = false;
      void unlisten.then((off) => off()).catch(() => {});
    };
  }, []);

  const setupReady = setup?.ready ?? true;
  useEffect(() => {
    if (setupReady) void refresh();
  }, [setupReady, refresh]);

  const handlePasteButton = useCallback(async () => {
    const txt = await readClipboardText();
    handlePastedText(txt, lang);
  }, [handlePastedText, lang]);

  // Global keyboard shortcuts (Escape + Cmd/Ctrl+V outside text inputs)
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        setCtxMenu(null);
        if (logJobId) setLogJobId(null);
        else if (settingsOpen) setSettingsOpen(false);
        else if (newSheetInitial !== null) setNewSheetInitial(null);
        return;
      }
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);
      if (
        !inInput &&
        (e.metaKey || e.ctrlKey) &&
        e.key.toLowerCase() === "v" &&
        newSheetInitial === null &&
        !settingsOpen
      ) {
        e.preventDefault();
        void handlePasteButton();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handlePasteButton, logJobId, newSheetInitial, settingsOpen]);

  // Dismiss context menu on click anywhere
  useEffect(() => {
    if (!ctxMenu) return;
    const dismiss = () => setCtxMenu(null);
    window.addEventListener("click", dismiss);
    return () => window.removeEventListener("click", dismiss);
  }, [ctxMenu]);

  const jobs = snapshot?.jobs ?? [];

  const filterCounts = useMemo<Record<FilterKey, number>>(() => {
    let active = 0;
    let done = 0;
    let error = 0;
    for (const j of jobs) {
      if (
        j.status === "queued" ||
        j.status === "running" ||
        j.status === "paused" ||
        j.status === "waiting"
      ) {
        active += 1;
      } else if (j.status === "done") {
        done += 1;
      } else if (
        j.status === "error" ||
        j.status === "canceled" ||
        j.status === "interrupted"
      ) {
        error += 1;
      }
    }
    return { all: jobs.length, active, done, error };
  }, [jobs]);

  const visibleJobs = useMemo(() => {
    const q = search.trim().toLowerCase();
    return jobs.filter((j) => {
      if (filter === "active") {
        if (
          j.status !== "queued" &&
          j.status !== "running" &&
          j.status !== "paused" &&
          j.status !== "waiting"
        ) {
          return false;
        }
      } else if (filter === "done") {
        if (j.status !== "done") return false;
      } else if (filter === "error") {
        if (
          j.status !== "error" &&
          j.status !== "canceled" &&
          j.status !== "interrupted"
        ) {
          return false;
        }
      }
      if (!q) return true;
      return (
        j.name.toLowerCase().includes(q) ||
        j.dest.toLowerCase().includes(q) ||
        j.url.toLowerCase().includes(q) ||
        (j.current_file?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [filter, jobs, search]);

  const hasTerminalJobs = useMemo(
    () =>
      jobs.some(
        (j) =>
          j.status === "done" || j.status === "error" || j.status === "canceled"
      ),
    [jobs]
  );

  const handleAction = useCallback(
    async (jobId: string, act: JobAction) => {
      try {
        await jobAction(jobId, act);
        await refresh();
      } catch (err) {
        showToast(String(err), true);
      }
    },
    [refresh, showToast]
  );

  const handleOpenFolder = useCallback(
    async (jobId: string) => {
      try {
        await openJobFolder(jobId);
      } catch (err) {
        showToast(String(err), true);
      }
    },
    [showToast]
  );

  const handleClearFinished = useCallback(async () => {
    try {
      const n = await clearFinished();
      if (n > 0) showToast(t.toasts.cleared(n));
      await refresh();
    } catch (err) {
      showToast(String(err), true);
    }
  }, [refresh, showToast, t]);

  const handleContextMenu = useCallback((e: MouseEvent, job: JobView) => {
    e.preventDefault();
    setCtxMenu({
      x: Math.min(e.clientX, window.innerWidth - 200),
      y: Math.min(e.clientY, window.innerHeight - 230),
      job,
    });
  }, []);

  const activePending = snapshot?.pending[0];
  const logJob = logJobId ? jobs.find((j) => j.id === logJobId) ?? null : null;

  const isMac =
    typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");

  return (
    <div
      className={`h-screen w-screen flex overflow-hidden text-neutral-900 dark:text-neutral-100 ${
        isMac ? "" : "bg-[#f5f5f7] dark:bg-[#252527]"
      }`}
    >
      <Sidebar
        filter={filter}
        onSelectFilter={setFilter}
        counts={filterCounts}
        gdown={snapshot?.gdown ?? null}
        onOpenSettings={() => setSettingsOpen(true)}
        t={t}
      />

      <main className="flex-1 min-w-0 flex flex-col bg-white dark:bg-[#1e1e1e]">
        <Toolbar
          title={t.filters[filter]}
          count={visibleJobs.length}
          search={search}
          onSearchChange={setSearch}
          hasTerminalJobs={hasTerminalJobs}
          onClearFinished={() => void handleClearFinished()}
          onPasteLink={() => void handlePasteButton()}
          onNewDownload={() => setNewSheetInitial("")}
          t={t}
        />

        {/* In-window discreet notices (no OS notification popups) */}
        {snapshot && snapshot.notices.length > 0 && (
          <div className="px-4 py-2 border-b border-black/[0.06] dark:border-white/[0.06] bg-black/[0.02] dark:bg-white/[0.02] space-y-1">
            {snapshot.notices.slice(0, 2).map((n) => (
              <div
                key={n.id}
                className={`flex items-center gap-2 text-[11.5px] ${
                  n.error
                    ? "text-rose-600 dark:text-rose-400"
                    : "text-neutral-600 dark:text-neutral-300"
                }`}
              >
                <AlertCircle className="w-3.5 h-3.5 shrink-0" />
                <span className="truncate">{n.text}</span>
              </div>
            ))}
          </div>
        )}

        <div className="flex-1 overflow-y-auto">
          {visibleJobs.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center px-8 text-center">
              <div className="w-11 h-11 rounded-2xl bg-black/[0.04] dark:bg-white/[0.06] flex items-center justify-center text-neutral-400 mb-3">
                <CloudDownload className="w-5 h-5" strokeWidth={1.6} />
              </div>
              <p className="text-[13.5px] font-medium text-neutral-800 dark:text-neutral-200">
                {jobs.length === 0 ? t.emptyTitle : t.emptyFiltered}
              </p>
              {jobs.length === 0 && (
                <p className="mt-1 text-[12px] text-neutral-500 dark:text-neutral-400 max-w-sm leading-relaxed">
                  {t.emptySubtitle}
                </p>
              )}
            </div>
          ) : (
            <div>
              {visibleJobs.map((job) => (
                <JobRow
                  key={job.id}
                  job={job}
                  lang={lang}
                  t={t}
                  onAction={(id, act) => void handleAction(id, act)}
                  onOpenFolder={(id) => void handleOpenFolder(id)}
                  onViewLog={(id) => setLogJobId(id)}
                  onContextMenu={handleContextMenu}
                />
              ))}
            </div>
          )}
        </div>

        <UnifiedLogBar
          logSeq={snapshot?.log_seq ?? 0}
          lastLog={snapshot?.last_log ?? null}
          jobs={jobs}
          t={t}
        />
      </main>

      {/* Right-click macOS context menu */}
      {ctxMenu && (
        <div
          style={{ left: ctxMenu.x, top: ctxMenu.y }}
          onClick={(e) => e.stopPropagation()}
          className="fixed z-50 w-48 py-1 rounded-lg bg-white/95 dark:bg-[#2a2a2d]/95 backdrop-blur-md border border-black/15 dark:border-white/15 shadow-xl text-[12.5px]"
        >
          {(ctxMenu.job.status === "running" ||
            ctxMenu.job.status === "waiting" ||
            ctxMenu.job.status === "queued") && (
            <button
              type="button"
              onClick={() => {
                void handleAction(ctxMenu.job.id, "pause");
                setCtxMenu(null);
              }}
              className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
            >
              <Pause className="w-3.5 h-3.5" />
              {t.actions.pause}
            </button>
          )}
          {(ctxMenu.job.status === "paused" ||
            ctxMenu.job.status === "error" ||
            ctxMenu.job.status === "interrupted" ||
            ctxMenu.job.status === "canceled") && (
            <button
              type="button"
              onClick={() => {
                void handleAction(ctxMenu.job.id, "resume");
                setCtxMenu(null);
              }}
              className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
            >
              <Play className="w-3.5 h-3.5" />
              {t.actions.resume}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              void handleAction(ctxMenu.job.id, "restart");
              setCtxMenu(null);
            }}
            className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
          >
            <RotateCcw className="w-3.5 h-3.5" />
            {t.actions.restart}
          </button>
          <button
            type="button"
            onClick={() => {
              void handleOpenFolder(ctxMenu.job.id);
              setCtxMenu(null);
            }}
            className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
          >
            <FolderOpen className="w-3.5 h-3.5" />
            {t.actions.reveal}
          </button>
          <button
            type="button"
            onClick={() => {
              setLogJobId(ctxMenu.job.id);
              setCtxMenu(null);
            }}
            className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
          >
            <ScrollText className="w-3.5 h-3.5" />
            {t.actions.log}
          </button>
          <button
            type="button"
            onClick={() => {
              void writeClipboardText(ctxMenu.job.url);
              showToast(t.toasts.linkCopied);
              setCtxMenu(null);
            }}
            className="w-full px-3 py-1.5 text-left flex items-center gap-2 hover:bg-[#007aff] hover:text-white"
          >
            <Copy className="w-3.5 h-3.5" />
            {t.actions.copyLink}
          </button>
          <div className="my-1 border-t border-black/10 dark:border-white/10" />
          {ctxMenu.job.status === "running" ||
          ctxMenu.job.status === "waiting" ||
          ctxMenu.job.status === "paused" ||
          ctxMenu.job.status === "queued" ? (
            <button
              type="button"
              onClick={() => {
                void handleAction(ctxMenu.job.id, "cancel");
                setCtxMenu(null);
              }}
              className="w-full px-3 py-1.5 text-left flex items-center gap-2 text-rose-600 dark:text-rose-400 hover:bg-rose-500 hover:text-white"
            >
              <X className="w-3.5 h-3.5" />
              {t.actions.cancel}
            </button>
          ) : (
            <button
              type="button"
              onClick={() => {
                void handleAction(ctxMenu.job.id, "remove");
                setCtxMenu(null);
              }}
              className="w-full px-3 py-1.5 text-left flex items-center gap-2 text-rose-600 dark:text-rose-400 hover:bg-rose-500 hover:text-white"
            >
              <Trash2 className="w-3.5 h-3.5" />
              {t.actions.remove}
            </button>
          )}
        </div>
      )}

      {/* Sheets & Modals */}
      {newSheetInitial !== null && snapshot && (
        <NewDownloadSheet
          initialUrls={newSheetInitial}
          config={snapshot.config}
          t={t}
          onClose={() => setNewSheetInitial(null)}
          onCreated={(res) => {
            if (res.created.length > 0) {
              showToast(t.toasts.queued(res.created.length));
            } else if (res.duplicates.length > 0) {
              showToast(t.toasts.alreadyActive);
            }
            void refresh();
          }}
          onError={(msg) => showToast(msg, true)}
        />
      )}

      {activePending && snapshot && (
        <ExtensionRequestSheet
          request={activePending}
          config={snapshot.config}
          t={t}
          onAnswered={(accepted) => {
            if (accepted) showToast(t.toasts.requestAccepted);
            void refresh();
          }}
          onError={(msg) => showToast(msg, true)}
        />
      )}

      {logJob && (
        <LogSheet job={logJob} t={t} onClose={() => setLogJobId(null)} />
      )}

      {settingsOpen && snapshot && (
        <SettingsModal
          config={snapshot.config}
          gdown={snapshot.gdown}
          lang={lang}
          t={t}
          onChangeLang={changeLang}
          onSaved={(snap) => {
            setSnapshot(snap);
            showToast(t.toasts.settingsSaved);
          }}
          onClose={() => setSettingsOpen(false)}
        />
      )}

      {setup && !setup.ready && (
        <SetupModal
          status={setup}
          t={t}
          onRetry={() => {
            void runSetup(false);
          }}
        />
      )}

      {snapshot && !snapshot.config.onboarded && setupReady && (
        <PermissionsOnboarding
          t={t}
          onClose={(snap) => {
            if (snap) setSnapshot(snap);
            else void refresh();
          }}
        />
      )}

      {/* Bottom toast */}
      {toast && (
        <div
          className={`fixed bottom-11 left-1/2 -translate-x-1/2 z-50 px-3.5 py-2 rounded-lg text-[12px] font-medium shadow-lg border backdrop-blur-md ${
            toast.error
              ? "bg-rose-600/95 text-white border-rose-500"
              : "bg-neutral-900/90 dark:bg-neutral-800/95 text-white border-white/10"
          }`}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}
