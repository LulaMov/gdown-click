import {
  File as FileIcon,
  Folder,
  FolderOpen,
  Lock,
  Pause,
  Play,
  RotateCcw,
  ScrollText,
  Trash2,
  X,
} from "lucide-react";
import type { MouseEvent } from "react";
import { translatePhase, type Messages } from "../i18n";
import { formatBytes } from "../lib/format";
import type { JobAction, JobView, Lang } from "../types";

interface JobRowProps {
  job: JobView;
  lang: Lang;
  t: Messages;
  onAction: (jobId: string, act: JobAction) => void;
  onOpenFolder: (jobId: string) => void;
  onViewLog: (jobId: string) => void;
  onContextMenu: (e: MouseEvent, job: JobView) => void;
}

export function JobRow({
  job,
  lang,
  t,
  onAction,
  onOpenFolder,
  onViewLog,
  onContextMenu,
}: JobRowProps) {
  const isRunning = job.status === "running";
  const isWaiting = job.status === "waiting";
  const isPaused = job.status === "paused";
  const isQueued = job.status === "queued";
  const isDone = job.status === "done";
  const isError = job.status === "error";
  const isActive = isRunning || isWaiting || isPaused || isQueued;
  const isTerminal =
    isDone || isError || job.status === "canceled" || job.status === "interrupted";

  const indeterminate =
    (isRunning || isWaiting) &&
    job.percent <= 0 &&
    (job.file_percent == null || job.file_percent <= 0);

  const barColor = isDone
    ? "bg-emerald-500"
    : isError || job.status === "canceled"
    ? "bg-rose-500"
    : isPaused || isWaiting || job.status === "interrupted"
    ? "bg-amber-500"
    : "bg-[#007aff]";

  const dotColor = isDone
    ? "bg-emerald-500"
    : isError || job.status === "canceled"
    ? "bg-rose-500"
    : isPaused || isWaiting || job.status === "interrupted"
    ? "bg-amber-500"
    : isRunning
    ? "bg-[#007aff]"
    : "bg-neutral-400";

  const statusText = t.status[job.status] ?? job.status;
  const phaseText = translatePhase(job.phase, lang);

  const hasSizeInfo = job.downloaded_bytes > 0 || job.total_bytes != null;
  const approx = job.total_bytes_estimated && !isDone ? "~" : "";
  const downloadedStr = formatBytes(job.downloaded_bytes);
  const totalStr =
    job.total_bytes != null ? `${approx}${formatBytes(job.total_bytes)}` : "—";
  const rawRemaining =
    job.remaining_bytes ??
    (job.total_bytes != null
      ? Math.max(0, job.total_bytes - job.downloaded_bytes)
      : null);
  const remainingStr = isDone
    ? "0 B"
    : rawRemaining != null
    ? `${approx}${formatBytes(rawRemaining)}`
    : "—";

  return (
    <div
      onContextMenu={(e) => onContextMenu(e, job)}
      className="group px-4 py-3 border-b border-black/[0.06] dark:border-white/[0.06] hover:bg-black/[0.025] dark:hover:bg-white/[0.03] transition-colors"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-start gap-2.5 min-w-0 flex-1">
          <div className="mt-0.5 text-neutral-500 dark:text-neutral-400 shrink-0">
            {job.mode === "folder" ? (
              <Folder className="w-4 h-4 text-[#007aff]" strokeWidth={1.8} />
            ) : (
              <FileIcon className="w-4 h-4 text-neutral-500" strokeWidth={1.8} />
            )}
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2 min-w-0">
              <span className="text-[13px] font-medium text-neutral-900 dark:text-neutral-100 truncate">
                {job.name}
              </span>
              {job.private && (
                <span
                  title={t.privateTag}
                  className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-medium bg-black/[0.06] dark:bg-white/[0.08] text-neutral-600 dark:text-neutral-300 shrink-0"
                >
                  <Lock className="w-2.5 h-2.5" />
                  {t.privateTag}
                </span>
              )}
              <span className="inline-flex items-center gap-1.5 text-[11px] text-neutral-500 dark:text-neutral-400 shrink-0">
                <span className={`w-1.5 h-1.5 rounded-full ${dotColor}`} />
                {statusText}
              </span>
            </div>

            <div className="text-[11px] text-neutral-500 dark:text-neutral-400 truncate mt-0.5">
              {job.dest}
            </div>
          </div>
        </div>

        {/* Inline action buttons */}
        <div className="flex items-center gap-1 shrink-0">
          {(isRunning || isWaiting || isQueued) && (
            <button
              type="button"
              onClick={() => onAction(job.id, "pause")}
              title={t.actions.pause}
              className="p-1.5 rounded-md text-neutral-600 dark:text-neutral-300 hover:bg-black/[0.07] dark:hover:bg-white/[0.1] transition-colors"
            >
              <Pause className="w-3.5 h-3.5" strokeWidth={1.9} />
            </button>
          )}

          {(isPaused || isError || job.status === "interrupted" || job.status === "canceled") && (
            <button
              type="button"
              onClick={() => onAction(job.id, "resume")}
              title={t.actions.resume}
              className="p-1.5 rounded-md text-[#007aff] hover:bg-[#007aff]/10 transition-colors"
            >
              <Play className="w-3.5 h-3.5" strokeWidth={2} />
            </button>
          )}

          <button
            type="button"
            onClick={() => onAction(job.id, "restart")}
            title={t.actions.restart}
            className="p-1.5 rounded-md text-neutral-500 dark:text-neutral-400 hover:text-neutral-900 dark:hover:text-neutral-100 hover:bg-black/[0.07] dark:hover:bg-white/[0.1] transition-colors opacity-75 group-hover:opacity-100"
          >
            <RotateCcw className="w-3.5 h-3.5" strokeWidth={1.8} />
          </button>

          <button
            type="button"
            onClick={() => onOpenFolder(job.id)}
            title={t.actions.reveal}
            className="p-1.5 rounded-md text-neutral-500 dark:text-neutral-400 hover:text-neutral-900 dark:hover:text-neutral-100 hover:bg-black/[0.07] dark:hover:bg-white/[0.1] transition-colors opacity-75 group-hover:opacity-100"
          >
            <FolderOpen className="w-3.5 h-3.5" strokeWidth={1.8} />
          </button>

          <button
            type="button"
            onClick={() => onViewLog(job.id)}
            title={t.actions.log}
            className="p-1.5 rounded-md text-neutral-500 dark:text-neutral-400 hover:text-neutral-900 dark:hover:text-neutral-100 hover:bg-black/[0.07] dark:hover:bg-white/[0.1] transition-colors opacity-75 group-hover:opacity-100"
          >
            <ScrollText className="w-3.5 h-3.5" strokeWidth={1.8} />
          </button>

          {isActive ? (
            <button
              type="button"
              onClick={() => onAction(job.id, "cancel")}
              title={t.actions.cancel}
              className="p-1.5 rounded-md text-neutral-500 dark:text-neutral-400 hover:text-rose-500 hover:bg-rose-500/10 transition-colors"
            >
              <X className="w-3.5 h-3.5" strokeWidth={1.9} />
            </button>
          ) : (
            isTerminal && (
              <button
                type="button"
                onClick={() => onAction(job.id, "remove")}
                title={t.actions.remove}
                className="p-1.5 rounded-md text-neutral-500 dark:text-neutral-400 hover:text-rose-500 hover:bg-rose-500/10 transition-colors opacity-75 group-hover:opacity-100"
              >
                <Trash2 className="w-3.5 h-3.5" strokeWidth={1.8} />
              </button>
            )
          )}
        </div>
      </div>

      {/* Progress bar */}
      <div className="mt-2 h-1 w-full rounded-full bg-black/[0.08] dark:bg-white/[0.1] overflow-hidden">
        {indeterminate ? (
          <div className={`h-full rounded-full ${barColor} progress-indeterminate`} />
        ) : (
          <div
            className={`h-full rounded-full ${barColor} transition-[width] duration-200 ease-out`}
            style={{ width: `${Math.max(0, Math.min(100, job.percent))}%` }}
          />
        )}
      </div>

      {/* Transfer size & stats row */}
      <div className="mt-1.5 flex items-center justify-between gap-3 flex-wrap text-[11px] text-neutral-500 dark:text-neutral-400 tabular-nums">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          {job.mode === "folder" && (
            <span>{t.filesCount(job.done_files, job.total_files)}</span>
          )}

          {hasSizeInfo ? (
            <div className="flex items-center gap-2 flex-wrap">
              {job.mode === "folder" && (
                <span className="text-neutral-300 dark:text-neutral-600">·</span>
              )}
              <span>
                {t.sizes.total}:{" "}
                <strong className="font-medium text-neutral-700 dark:text-neutral-200">
                  {totalStr}
                </strong>
              </span>
              <span className="text-neutral-300 dark:text-neutral-600">·</span>
              <span>
                {t.sizes.downloaded}:{" "}
                <strong className="font-medium text-neutral-700 dark:text-neutral-200">
                  {downloadedStr}
                </strong>
              </span>
              <span className="text-neutral-300 dark:text-neutral-600">·</span>
              <span>
                {t.sizes.remaining}:{" "}
                <strong className="font-medium text-neutral-700 dark:text-neutral-200">
                  {remainingStr}
                </strong>
              </span>
            </div>
          ) : (
            phaseText && <span className="truncate">{phaseText}</span>
          )}
        </div>

        <div className="flex items-center gap-2.5 shrink-0 ml-auto">
          {job.attempts > 1 && isActive && (
            <span>{t.attemptTag(job.attempts, job.tries)}</span>
          )}
          {job.speed && <span>{job.speed}</span>}
          {job.eta && <span>{job.eta}</span>}
          <span className="font-medium text-neutral-700 dark:text-neutral-200">
            {job.percent.toFixed(isDone ? 0 : 1)}%
          </span>
        </div>
      </div>

      {/* Active filename or phase sub-line */}
      {(job.current_file || (hasSizeInfo && phaseText && !isDone)) && (
        <div className="mt-0.5 flex items-center gap-2 text-[10.5px] text-neutral-400 dark:text-neutral-500 min-w-0">
          {job.current_file ? (
            <span className="font-mono truncate">{job.current_file}</span>
          ) : (
            <span className="truncate">{phaseText}</span>
          )}
        </div>
      )}

      {job.error && (
        <p className="mt-1.5 text-[11px] text-rose-600 dark:text-rose-400 break-words leading-snug">
          {job.error}
        </p>
      )}
    </div>
  );
}
