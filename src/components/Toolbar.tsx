import { ClipboardPaste, Plus, Search, Trash2, X } from "lucide-react";
import type { Messages } from "../i18n";

interface ToolbarProps {
  title: string;
  count: number;
  search: string;
  onSearchChange: (val: string) => void;
  hasTerminalJobs: boolean;
  onClearFinished: () => void;
  onPasteLink: () => void;
  onNewDownload: () => void;
  t: Messages;
}

export function Toolbar({
  title,
  count,
  search,
  onSearchChange,
  hasTerminalJobs,
  onClearFinished,
  onPasteLink,
  onNewDownload,
  t,
}: ToolbarProps) {
  return (
    <header
      data-tauri-drag-region
      className="h-[52px] shrink-0 flex items-center justify-between gap-3 px-4 border-b border-black/[0.08] dark:border-white/[0.08]"
    >
      <div
        data-tauri-drag-region
        className="flex items-baseline gap-2 min-w-0 select-none"
      >
        <h1
          data-tauri-drag-region
          className="text-[14px] font-semibold text-neutral-900 dark:text-neutral-100 truncate"
        >
          {title}
        </h1>
        <span
          data-tauri-drag-region
          className="tabular-nums text-[12px] text-neutral-400 dark:text-neutral-500"
        >
          {count}
        </span>
      </div>

      <div className="flex items-center gap-1.5">
        <div className="relative flex items-center">
          <Search className="w-3.5 h-3.5 text-neutral-400 absolute left-2 pointer-events-none" />
          <input
            type="text"
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder={t.searchPlaceholder}
            className="h-7 w-40 pl-7 pr-6 rounded-md text-[12px] bg-black/[0.05] dark:bg-white/[0.07] border border-black/[0.08] dark:border-white/[0.09] text-neutral-900 dark:text-neutral-100 placeholder:text-neutral-400 focus:outline-none focus:ring-2 focus:ring-[#007aff]/40"
          />
          {search && (
            <button
              type="button"
              onClick={() => onSearchChange("")}
              className="absolute right-1.5 text-neutral-400 hover:text-neutral-600 dark:hover:text-neutral-200"
            >
              <X className="w-3 h-3" />
            </button>
          )}
        </div>

        {hasTerminalJobs && (
          <button
            type="button"
            onClick={onClearFinished}
            title={t.clearFinished}
            className="h-7 px-2.5 rounded-md text-[12px] font-medium flex items-center gap-1.5 text-neutral-700 dark:text-neutral-200 bg-black/[0.04] dark:bg-white/[0.06] hover:bg-black/[0.08] dark:hover:bg-white/[0.11] border border-black/[0.08] dark:border-white/[0.09] transition-colors"
          >
            <Trash2 className="w-3.5 h-3.5" strokeWidth={1.8} />
            <span>{t.clearFinished}</span>
          </button>
        )}

        <button
          type="button"
          onClick={onPasteLink}
          title={`${t.pasteLink} (⌘V)`}
          className="h-7 px-2.5 rounded-md text-[12px] font-medium flex items-center gap-1.5 text-neutral-700 dark:text-neutral-200 bg-black/[0.04] dark:bg-white/[0.06] hover:bg-black/[0.08] dark:hover:bg-white/[0.11] border border-black/[0.08] dark:border-white/[0.09] transition-colors"
        >
          <ClipboardPaste className="w-3.5 h-3.5" strokeWidth={1.8} />
          <span className="hidden sm:inline">{t.pasteLink}</span>
        </button>

        <button
          type="button"
          onClick={onNewDownload}
          title={`${t.newDownload} (⌘N)`}
          className="h-7 px-2.5 rounded-md text-[12px] font-medium flex items-center gap-1 text-white bg-[#007aff] hover:bg-[#0066d6] active:bg-[#0059bd] shadow-xs transition-colors"
        >
          <Plus className="w-3.5 h-3.5" strokeWidth={2.2} />
          <span>{t.newDownload}</span>
        </button>
      </div>
    </header>
  );
}
