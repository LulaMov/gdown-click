import {
  ArrowDown,
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  Eraser,
  Terminal,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { formatTime } from "../lib/format";
import { clearUnifiedLog, getUnifiedLog, writeClipboardText } from "../lib/tauri";
import type { JobView, UnifiedLogLine } from "../types";

const OPEN_STORAGE_KEY = "gdown-click-log-open";
const HEIGHT_STORAGE_KEY = "gdown-click-log-height";

const JOB_TAG_PALETTE = [
  "text-[#007aff] dark:text-[#5ac8fa]",
  "text-emerald-600 dark:text-emerald-400",
  "text-purple-600 dark:text-purple-400",
  "text-amber-600 dark:text-amber-400",
  "text-cyan-600 dark:text-cyan-400",
  "text-pink-600 dark:text-pink-400",
];

function tagColorForJob(jobId: string): string {
  let hash = 0;
  for (let i = 0; i < jobId.length; i += 1) {
    hash = (hash * 31 + jobId.charCodeAt(i)) >>> 0;
  }
  return JOB_TAG_PALETTE[hash % JOB_TAG_PALETTE.length];
}

function isErrorLine(text: string): boolean {
  const low = text.toLowerCase();
  return (
    low.startsWith("error") ||
    low.startsWith("failed") ||
    low.startsWith("traceback") ||
    low.includes("downloaderror") ||
    low.startsWith("canceled")
  );
}

interface UnifiedLogBarProps {
  logSeq: number;
  lastLog: UnifiedLogLine | null;
  jobs: JobView[];
  t: Messages;
}

export function UnifiedLogBar({
  logSeq,
  lastLog,
  jobs,
  t,
}: UnifiedLogBarProps) {
  const [open, setOpen] = useState<boolean>(() => {
    try {
      return localStorage.getItem(OPEN_STORAGE_KEY) === "1";
    } catch {
      return false;
    }
  });

  const [height, setHeight] = useState<number>(() => {
    try {
      const saved = Number(localStorage.getItem(HEIGHT_STORAGE_KEY));
      if (Number.isFinite(saved) && saved >= 130 && saved <= 480) return saved;
    } catch {
      // ignore
    }
    return 190;
  });

  const [lines, setLines] = useState<UnifiedLogLine[]>([]);
  const [jobFilter, setJobFilter] = useState<string>("all");
  const [copied, setCopied] = useState(false);
  const [stickBottom, setStickBottom] = useState(true);

  const scrollRef = useRef<HTMLDivElement>(null);

  const toggleOpen = useCallback(() => {
    setOpen((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(OPEN_STORAGE_KEY, next ? "1" : "0");
      } catch {
        // ignore
      }
      if (next) setStickBottom(true);
      return next;
    });
  }, []);

  // Fetch unified log whenever drawer is open and logSeq advances
  useEffect(() => {
    if (!open) return;
    let alive = true;
    void getUnifiedLog()
      .then((res) => {
        if (alive) setLines(res);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [open, logSeq]);

  const filteredLines = useMemo(() => {
    if (jobFilter === "all") return lines;
    return lines.filter((l) => l.job_id === jobFilter);
  }, [jobFilter, lines]);

  // Auto-scroll when pinned to bottom
  useEffect(() => {
    if (!open || !stickBottom) return;
    const el = scrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [filteredLines, open, stickBottom]);

  function handleScroll() {
    const el = scrollRef.current;
    if (!el) return;
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    setStickBottom(distFromBottom < 28);
  }

  // Drag-to-resize top handle
  function handleResizeStart(e: React.MouseEvent) {
    e.preventDefault();
    const startY = e.clientY;
    const startH = height;

    function onMove(ev: MouseEvent) {
      const delta = startY - ev.clientY;
      const maxH = Math.min(500, Math.max(200, window.innerHeight - 160));
      const nextH = Math.max(130, Math.min(maxH, startH + delta));
      setHeight(nextH);
      try {
        localStorage.setItem(HEIGHT_STORAGE_KEY, String(Math.round(nextH)));
      } catch {
        // ignore
      }
    }

    function onUp() {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    }

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  async function handleCopy() {
    const formatted = filteredLines
      .map((l) => `${formatTime(l.ts)} [${l.job_name}] ${l.text}`)
      .join("\n");
    await writeClipboardText(formatted);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  }

  async function handleClear() {
    try {
      await clearUnifiedLog();
      setLines([]);
    } catch {
      // ignore
    }
  }

  // Build unique process options from current jobs + log history
  const processOptions = useMemo(() => {
    const map = new Map<string, string>();
    for (const j of jobs) {
      map.set(j.id, j.name);
    }
    for (const l of lines) {
      if (!map.has(l.job_id)) {
        map.set(l.job_id, l.job_name);
      }
    }
    return Array.from(map.entries());
  }, [jobs, lines]);

  return (
    <section className="shrink-0 border-t border-black/10 dark:border-white/10 bg-neutral-100/85 dark:bg-[#18181a] flex flex-col select-none">
      {open && (
        <div
          onMouseDown={handleResizeStart}
          className="h-1 w-full cursor-row-resize hover:bg-[#007aff]/45 active:bg-[#007aff] transition-colors"
        />
      )}

      {/* Header / Minimized bar */}
      <div className="h-8 px-3 flex items-center justify-between gap-3">
        <button
          type="button"
          onClick={toggleOpen}
          className="inline-flex items-center gap-1.5 px-2 py-1 -ml-1 rounded-md text-[11.5px] font-medium text-neutral-700 dark:text-neutral-200 hover:bg-black/[0.06] dark:hover:bg-white/[0.08] transition-colors shrink-0"
        >
          <Terminal className="w-3.5 h-3.5 text-neutral-500 dark:text-neutral-400" />
          <span>{open ? t.unifiedLog.hideLog : t.unifiedLog.showLog}</span>
          {open ? (
            <ChevronDown className="w-3.5 h-3.5 text-neutral-400" />
          ) : (
            <ChevronUp className="w-3.5 h-3.5 text-neutral-400" />
          )}
        </button>

        {!open && lastLog && (
          <button
            type="button"
            onClick={toggleOpen}
            className="flex-1 min-w-0 text-left truncate font-mono text-[11px] text-neutral-500 dark:text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-200 transition-colors"
          >
            <span className={`font-medium ${tagColorForJob(lastLog.job_id)}`}>
              [{lastLog.job_name}]
            </span>{" "}
            <span>{lastLog.text}</span>
          </button>
        )}

        {open && (
          <div className="flex items-center gap-1.5 ml-auto">
            {!stickBottom && (
              <button
                type="button"
                onClick={() => {
                  setStickBottom(true);
                  if (scrollRef.current) {
                    scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
                  }
                }}
                title={t.unifiedLog.followTail}
                className="h-6 px-2 rounded text-[11px] font-medium flex items-center gap-1 bg-[#007aff]/12 text-[#007aff] hover:bg-[#007aff]/20 transition-colors"
              >
                <ArrowDown className="w-3 h-3" />
              </button>
            )}

            <select
              value={jobFilter}
              onChange={(e) => setJobFilter(e.target.value)}
              className="h-6 max-w-[180px] px-2 rounded text-[11px] bg-black/[0.05] dark:bg-white/[0.07] border border-black/10 dark:border-white/10 text-neutral-700 dark:text-neutral-200 focus:outline-none"
            >
              <option value="all">{t.unifiedLog.allProcesses}</option>
              {processOptions.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>

            <button
              type="button"
              onClick={() => void handleCopy()}
              disabled={filteredLines.length === 0}
              title={t.unifiedLog.copy}
              className="h-6 px-2 rounded text-[11px] font-medium flex items-center gap-1 text-neutral-600 dark:text-neutral-300 hover:bg-black/[0.06] dark:hover:bg-white/[0.09] disabled:opacity-40 transition-colors"
            >
              {copied ? (
                <Check className="w-3 h-3 text-emerald-500" />
              ) : (
                <Copy className="w-3 h-3" />
              )}
              <span>{copied ? t.unifiedLog.copied : t.unifiedLog.copy}</span>
            </button>

            <button
              type="button"
              onClick={() => void handleClear()}
              disabled={lines.length === 0}
              title={t.unifiedLog.clear}
              className="h-6 px-2 rounded text-[11px] font-medium flex items-center gap-1 text-neutral-600 dark:text-neutral-300 hover:bg-black/[0.06] dark:hover:bg-white/[0.09] disabled:opacity-40 transition-colors"
            >
              <Eraser className="w-3 h-3" />
              <span>{t.unifiedLog.clear}</span>
            </button>
          </div>
        )}
      </div>

      {/* Expanded unified console */}
      {open && (
        <div
          ref={scrollRef}
          onScroll={handleScroll}
          style={{ height }}
          className="overflow-y-auto px-3 py-2 border-t border-black/[0.07] dark:border-white/[0.07] bg-white/80 dark:bg-[#121214] font-mono text-[11px] leading-[1.55] select-text"
        >
          {filteredLines.length === 0 ? (
            <div className="h-full flex items-center justify-center text-neutral-400 dark:text-neutral-500 text-[11.5px] font-sans">
              {t.unifiedLog.empty}
            </div>
          ) : (
            <div className="space-y-0.5">
              {filteredLines.map((line) => {
                const err = isErrorLine(line.text);
                return (
                  <div
                    key={line.seq}
                    className="flex items-baseline gap-2 break-all"
                  >
                    <span className="tabular-nums text-[10.5px] text-neutral-400 dark:text-neutral-500 shrink-0 select-none">
                      {formatTime(line.ts)}
                    </span>
                    <span
                      className={`font-medium shrink-0 max-w-[170px] truncate ${tagColorForJob(
                        line.job_id
                      )}`}
                      title={line.job_name}
                    >
                      [{line.job_name}]
                    </span>
                    <span
                      className={
                        err
                          ? "text-rose-600 dark:text-rose-400"
                          : line.is_progress
                          ? "text-[#007aff] dark:text-[#5ac8fa]"
                          : "text-neutral-800 dark:text-neutral-200"
                      }
                    >
                      {line.text}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
