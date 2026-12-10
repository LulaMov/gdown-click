import { Check, Copy, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { getJobLog, writeClipboardText } from "../lib/tauri";
import type { JobView } from "../types";

interface LogSheetProps {
  job: JobView;
  t: Messages;
  onClose: () => void;
}

export function LogSheet({ job, t, onClose }: LogSheetProps) {
  const [log, setLog] = useState("");
  const [copied, setCopied] = useState(false);
  const preRef = useRef<HTMLPreElement>(null);
  const firstLoadRef = useRef(true);

  const isActive =
    job.status === "running" ||
    job.status === "waiting" ||
    job.status === "paused" ||
    job.status === "queued";

  useEffect(() => {
    let alive = true;
    firstLoadRef.current = true;

    async function load() {
      try {
        const text = await getJobLog(job.id);
        if (!alive) return;
        setLog(text);
        if (firstLoadRef.current) {
          firstLoadRef.current = false;
          requestAnimationFrame(() => {
            if (preRef.current) {
              preRef.current.scrollTop = preRef.current.scrollHeight;
            }
          });
        }
      } catch {
        // ignore missing log
      }
    }

    void load();
    if (!isActive) return () => { alive = false; };
    const timer = window.setInterval(() => {
      void load();
    }, 1500);

    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [job.id, isActive]);

  async function handleCopy() {
    await writeClipboardText(log);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  }

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/35 backdrop-blur-[2px] p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-2xl rounded-xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden flex flex-col max-h-[80vh]">
        <div className="px-5 py-3.5 border-b border-black/[0.08] dark:border-white/[0.08] flex items-center justify-between gap-3">
          <div className="min-w-0">
            <h2 className="text-[14px] font-semibold text-neutral-900 dark:text-neutral-100 truncate">
              {t.logSheet.title} — {job.name}
            </h2>
            <p className="text-[11px] font-mono text-neutral-500 dark:text-neutral-400 truncate">
              {job.log_path}
            </p>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => void handleCopy()}
              className="h-7 px-2.5 rounded-md text-[12px] font-medium flex items-center gap-1.5 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] border border-black/10 dark:border-white/10 text-neutral-700 dark:text-neutral-200"
            >
              {copied ? (
                <Check className="w-3.5 h-3.5 text-emerald-500" />
              ) : (
                <Copy className="w-3.5 h-3.5" />
              )}
              {copied ? t.logSheet.copied : t.logSheet.copy}
            </button>
            <button
              type="button"
              onClick={onClose}
              className="p-1 rounded-md text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-200 hover:bg-black/5 dark:hover:bg-white/10"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <pre
          ref={preRef}
          className="flex-1 overflow-auto p-4 text-[11.5px] leading-relaxed font-mono bg-neutral-50 dark:bg-[#18181a] text-neutral-800 dark:text-neutral-200 whitespace-pre-wrap select-text"
        >
          {log || t.logSheet.empty}
        </pre>

        <div className="px-5 py-2.5 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="h-7 px-3 rounded-md text-[12.5px] font-medium text-neutral-700 dark:text-neutral-200 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] border border-black/10 dark:border-white/10"
          >
            {t.logSheet.close}
          </button>
        </div>
      </div>
    </div>
  );
}
