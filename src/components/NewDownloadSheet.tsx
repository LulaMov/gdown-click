import { FolderOpen, Lock, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { createJobs, pickFolder } from "../lib/tauri";
import type { Config, CreateJobsResult } from "../types";

interface NewDownloadSheetProps {
  initialUrls: string;
  config: Config;
  t: Messages;
  onClose: () => void;
  onCreated: (res: CreateJobsResult) => void;
  onError: (msg: string) => void;
}

export function NewDownloadSheet({
  initialUrls,
  config,
  t,
  onClose,
  onCreated,
  onError,
}: NewDownloadSheetProps) {
  const [urlsText, setUrlsText] = useState(initialUrls);
  const [dest, setDest] = useState(config.destination);
  const [usePrivate, setUsePrivate] = useState(false);
  const [browser, setBrowser] = useState(config.cookies_from_browser || "brave");
  const [submitting, setSubmitting] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    textareaRef.current?.focus();
  }, []);

  async function handleChooseFolder() {
    try {
      const picked = await pickFolder(dest);
      if (picked) setDest(picked);
    } catch (err) {
      onError(String(err));
    }
  }

  async function handleSubmit() {
    const urls = urlsText
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (urls.length === 0 || submitting) return;

    setSubmitting(true);
    try {
      const res = await createJobs({
        urls,
        dest: dest.trim() || config.destination,
        title: null,
        use_shared_cookies: usePrivate && browser === "other",
        cookies_from_browser: usePrivate && browser !== "other" ? browser : null,
      });
      onCreated(res);
      onClose();
    } catch (err) {
      onError(String(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/35 backdrop-blur-[2px] p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-lg rounded-xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden">
        <div className="px-5 py-3.5 border-b border-black/[0.08] dark:border-white/[0.08] flex items-center justify-between">
          <div>
            <h2 className="text-[14px] font-semibold text-neutral-900 dark:text-neutral-100">
              {t.newSheet.title}
            </h2>
            <p className="text-[11.5px] text-neutral-500 dark:text-neutral-400">
              {t.newSheet.subtitle}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-200 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          <div>
            <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
              {t.newSheet.linksLabel}
            </label>
            <textarea
              ref={textareaRef}
              rows={3}
              value={urlsText}
              onChange={(e) => setUrlsText(e.target.value)}
              onKeyDown={(e) => {
                if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                  e.preventDefault();
                  void handleSubmit();
                }
              }}
              placeholder={t.newSheet.linksPlaceholder}
              className="w-full rounded-lg px-3 py-2 text-[12.5px] font-mono bg-black/[0.04] dark:bg-black/25 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 placeholder:text-neutral-400 focus:outline-none focus:ring-2 focus:ring-[#007aff]/40 resize-y"
            />
          </div>

          <div>
            <label className="block text-[12px] font-medium text-neutral-700 dark:text-neutral-300 mb-1.5">
              {t.newSheet.destLabel}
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
                {t.newSheet.choose}
              </button>
            </div>

            {config.recent.length > 0 && (
              <div className="mt-2 flex items-center gap-1.5 flex-wrap">
                <span className="text-[11px] text-neutral-400 mr-0.5">
                  {t.newSheet.recentLabel}:
                </span>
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

          <div className="pt-1 border-t border-black/[0.07] dark:border-white/[0.07] space-y-2">
            <div className="flex items-center justify-between gap-3 flex-wrap">
              <label className="inline-flex items-center gap-2 text-[12.5px] text-neutral-800 dark:text-neutral-200 cursor-pointer">
                <input
                  type="checkbox"
                  checked={usePrivate}
                  onChange={(e) => setUsePrivate(e.target.checked)}
                  className="rounded border-neutral-300 accent-[#007aff]"
                />
                <Lock className="w-3.5 h-3.5 text-neutral-400" />
                <span>{t.newSheet.privateFolder}</span>
              </label>

              {usePrivate && (
                <div className="flex items-center gap-2 text-[12px]">
                  <span className="text-neutral-500 dark:text-neutral-400">
                    {t.newSheet.useCookiesFrom}
                  </span>
                  <select
                    value={browser}
                    onChange={(e) => setBrowser(e.target.value)}
                    className="h-7 px-2 rounded-md bg-black/[0.05] dark:bg-black/30 border border-black/12 dark:border-white/12 text-neutral-900 dark:text-neutral-100 focus:outline-none"
                  >
                    <option value="brave">Brave</option>
                    <option value="chrome">Chrome</option>
                    <option value="safari">Safari</option>
                    <option value="firefox">Firefox</option>
                    <option value="other">{t.newSheet.browserOther}</option>
                  </select>
                </div>
              )}
            </div>
            <p className="text-[11px] text-neutral-500 dark:text-neutral-400 leading-relaxed">
              {t.newSheet.privateHint}
            </p>
          </div>
        </div>

        <div className="px-5 py-3 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-7 px-3 rounded-md text-[12.5px] font-medium text-neutral-700 dark:text-neutral-200 bg-black/[0.05] dark:bg-white/[0.08] hover:bg-black/[0.09] dark:hover:bg-white/[0.12] border border-black/10 dark:border-white/10"
          >
            {t.newSheet.cancel}
          </button>
          <button
            type="button"
            disabled={submitting || !urlsText.trim()}
            onClick={() => void handleSubmit()}
            className="h-7 px-3.5 rounded-md text-[12.5px] font-medium text-white bg-[#007aff] hover:bg-[#0066d6] disabled:opacity-45 shadow-xs"
          >
            {t.newSheet.submit}
          </button>
        </div>
      </div>
    </div>
  );
}
