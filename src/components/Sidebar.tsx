import {
  AlertCircle,
  ArrowDownCircle,
  CheckCircle2,
  Layers,
  Settings,
} from "lucide-react";
import type { Messages } from "../i18n";
import type { FilterKey, GdownInfo } from "../types";

interface SidebarProps {
  filter: FilterKey;
  onSelectFilter: (key: FilterKey) => void;
  counts: Record<FilterKey, number>;
  gdown: GdownInfo | null;
  onOpenSettings: () => void;
  t: Messages;
}

export function Sidebar({
  filter,
  onSelectFilter,
  counts,
  gdown,
  onOpenSettings,
  t,
}: SidebarProps) {
  const items: Array<{
    key: FilterKey;
    label: string;
    icon: typeof Layers;
    color: string;
  }> = [
    { key: "all", label: t.filters.all, icon: Layers, color: "text-[#007aff]" },
    {
      key: "active",
      label: t.filters.active,
      icon: ArrowDownCircle,
      color: "text-[#007aff]",
    },
    {
      key: "done",
      label: t.filters.done,
      icon: CheckCircle2,
      color: "text-emerald-500",
    },
    {
      key: "error",
      label: t.filters.error,
      icon: AlertCircle,
      color: "text-rose-500",
    },
  ];

  const isMac =
    typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");

  return (
    <aside className="w-[216px] shrink-0 flex flex-col border-r border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.02]">
      {/* Drag region clearing macOS traffic lights */}
      <div
        data-tauri-drag-region
        className={`${isMac ? "h-[52px]" : "h-10"} shrink-0 flex items-end px-4 pb-2`}
      >
        <span
          data-tauri-drag-region
          className="text-[11px] font-semibold uppercase tracking-wider text-neutral-500 dark:text-neutral-400 select-none"
        >
          gdown-click
        </span>
      </div>

      <nav className="flex-1 px-2.5 py-2 space-y-0.5 overflow-y-auto">
        {items.map((item) => {
          const Icon = item.icon;
          const active = filter === item.key;
          const count = counts[item.key];
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => onSelectFilter(item.key)}
              className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] transition-colors ${
                active
                  ? "bg-black/[0.09] dark:bg-white/[0.13] text-neutral-950 dark:text-white font-medium"
                  : "text-neutral-700 dark:text-neutral-300 hover:bg-black/[0.04] dark:hover:bg-white/[0.06]"
              }`}
            >
              <span className="flex items-center gap-2 min-w-0">
                <Icon
                  className={`w-4 h-4 shrink-0 ${
                    active ? item.color : "text-neutral-500 dark:text-neutral-400"
                  }`}
                  strokeWidth={1.8}
                />
                <span className="truncate">{item.label}</span>
              </span>
              <span className="tabular-nums text-[11px] text-neutral-500 dark:text-neutral-400 pl-2">
                {count}
              </span>
            </button>
          );
        })}
      </nav>

      <div className="px-3 py-2.5 border-t border-black/10 dark:border-white/10 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 min-w-0 text-[11px] text-neutral-500 dark:text-neutral-400">
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${
              gdown?.path ? "bg-emerald-500" : "bg-amber-500"
            }`}
          />
          <span className="truncate">
            {gdown?.version
              ? t.gdownReady(gdown.version)
              : gdown?.path
              ? "gdown"
              : t.gdownMissing}
          </span>
        </div>

        <button
          type="button"
          onClick={onOpenSettings}
          title={`${t.settings} (⌘,)`}
          className="p-1.5 rounded-md text-neutral-600 dark:text-neutral-300 hover:bg-black/[0.06] dark:hover:bg-white/[0.09] transition-colors"
        >
          <Settings className="w-3.5 h-3.5" strokeWidth={1.8} />
        </button>
      </div>
    </aside>
  );
}
