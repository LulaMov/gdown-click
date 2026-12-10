import { Cookie, File as FileIcon, Folder, FolderOpen } from "lucide-react";
import { useEffect, useState } from "react";
import type { Messages } from "../i18n";
import { answerRequest, pickFolder } from "../lib/tauri";
import type { Config, PendingRequestPublic } from "../types";

interface ExtensionRequestSheetProps {
  request: PendingRequestPublic;
  config: Config;
  t: Messages;
  onAnswered: (accepted: boolean) => void;
  onError: (msg: string) => void;
}

export function ExtensionRequestSheet({
  request,
  config,
  t,
  onAnswered,
  onError,
}: ExtensionRequestSheetProps) {
  const [dest, setDest] = useState(request.dest || config.destination);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setDest(request.dest || config.destination);
  }, [request.id, request.dest, config.destination]);

  async function handleChooseFolder() {
    try {
      const picked = await pickFolder(dest);
      if (picked) setDest(picked);
    } catch (err) {
      onError(String(err));
    }
  }

  async function handleAnswer(accept: boolean) {
    if (busy) return;
    setBusy(true);
    try {
      await answerRequest(request.id, accept, accept ? dest : null);
      onAnswered(accept);
    } catch (err) {
      onError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-[2px] p-4">
      <div className="w-full max-w-lg rounded-xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden">
        <div className="px-5 py-4 border-b border-black/[0.08] dark:border-white/[0.08] flex items-start gap-3">
          <div className="p-2 rounded-lg bg-[#007aff]/12 text-[#007aff] shrink-0">
            {request.kind === "folder" ? (
              <Folder className="w-5 h-5" />
            ) : (
              <FileIcon className="w-5 h-5" />
            )}
          </div>
          <div className="min-w-0 flex-1">
            <h2 className="text-[14px] font-semibold text-neutral-900 dark:text-neutral-100">
              {t.extSheet.title}
            </h2>
            <p className="text-[11.5px] text-neutral-500 dark:text-neutral-400">
              {t.extSheet.subtitle}
            </p>
          </div>
        </div>

        <div className="p-5 space-y-4">
          <div className="rounded-lg p-3 bg-black/[0.035] dark:bg-black/25 border border-black/[0.08] dark:border-white/[0.08] space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[13px] font-medium text-neutral-900 dark:text-neutral-100 truncate">
                {request.title ||
                  (request.kind === "folder"
                    ? t.extSheet.folderKind
                    : t.extSheet.fileKind)}
              </span>
              {request.cookie_count > 0 && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] bg-emerald-500/12 text-emerald-600 dark:text-emerald-400 shrink-0">
                  <Cookie className="w-3 h-3" />
                  {t.extSheet.cookiesAttached(request.cookie_count)}
                </span>
              )}
            </div>
            <div className="text-[11px] font-mono text-neutral-500 dark:text-neutral-400 break-all">
              {request.url}
            </div>
          </div>

          <div>
            <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
              {t.extSheet.destLabel}
            </label>
            <div className="flex items-center gap-2">
              <input
                type="text"
                value={dest}
                onChange={(e) => setDest(e.target.value)}
                className="flex-1 h-8 rounded-lg px-2.5 text-[12.5px] font-mono bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 focus:outline-none focus:ring-2 focus:ring-[#007aff]/40"
              />
              <button
                type="button"
                onClick={handleChooseFolder}
                className="h-8 px-3 rounded-lg text-[12px] font-medium flex items-center gap-1.5 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.13] border border-black/10 dark:border-white/12 text-neutral-800 dark:text-neutral-100 shrink-0"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                {t.extSheet.choose}
              </button>
            </div>

            {config.recent.length > 0 && (
              <div className="mt-2 flex items-center gap-1.5 flex-wrap">
                {config.recent.map((r) => (
                  <button
                    key={r}
                    type="button"
                    onClick={() => setDest(r)}
                    title={r}
                    className={`px-2 py-0.5 rounded-md text-[11px] font-mono max-w-[210px] truncate border transition-colors ${
                      dest === r
                        ? "border-[#007aff] bg-[#007aff]/10 text-[#007aff]"
                        : "border-black/10 dark:border-white/10 text-neutral-600 dark:text-neutral-300 hover:bg-black/5 dark:hover:bg-white/5"
                    }`}
                  >
                    {r}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>

        <div className="px-5 py-3 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex items-center justify-end gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleAnswer(false)}
            className="h-7 px-3 rounded-md text-[12.5px] font-medium text-neutral-700 dark:text-neutral-200 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] border border-black/10 dark:border-white/10"
          >
            {t.extSheet.ignore}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleAnswer(true)}
            className="h-7 px-3.5 rounded-md text-[12.5px] font-medium text-white bg-[#007aff] hover:bg-[#0066d6] disabled:opacity-45 shadow-xs"
          >
            {t.extSheet.download}
          </button>
        </div>
      </div>
    </div>
  );
}
