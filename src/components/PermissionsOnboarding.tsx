import { BellRing, ShieldCheck, Sparkles, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { Messages } from "../i18n";
import {
  openPrivacySettings,
  permissionsStatus,
  requestNotificationPermission,
  revealAppBundle,
  updateConfig,
} from "../lib/tauri";
import type { PermissionsReport, Snapshot } from "../types";

interface PermissionsOnboardingProps {
  t: Messages;
  onClose: (snap: Snapshot | null) => void;
}

/**
 * Primeira execução: pede as duas permissões que importam (notificações e acesso aos dados do
 * navegador) sem obrigar o usuário a caçar os Ajustes do Sistema. A flag `onboarded` fica no
 * config.json, então o modal aparece uma única vez por instalação.
 */
export function PermissionsOnboarding({ t, onClose }: PermissionsOnboardingProps) {
  const [report, setReport] = useState<PermissionsReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      setReport(await permissionsStatus());
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function finish() {
    if (saving) return;
    setSaving(true);
    try {
      const snap = await updateConfig({ onboarded: true });
      onClose(snap);
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }

  async function allowNotifications() {
    try {
      await requestNotificationPermission();
      await refresh();
    } catch (err) {
      setError(String(err));
    }
  }

  async function openPane(pane: "fda" | "notifications") {
    try {
      await openPrivacySettings(pane);
    } catch (err) {
      setError(String(err));
    }
  }

  const notificationsOk = report?.notifications === "granted";
  const cookiesOk =
    report !== null &&
    (report.full_disk_access === "granted" ||
      report.browsers.some((b) => b.cookies_db_access === "accessible"));

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/40 backdrop-blur-[2px] p-4">
      <div className="w-full max-w-md rounded-2xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden">
        <div className="px-5 pt-5 pb-3 flex items-start gap-3">
          <div className="p-2 rounded-xl bg-[#007aff]/12 text-[#007aff] shrink-0">
            <Sparkles className="w-5 h-5" />
          </div>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold text-neutral-900 dark:text-neutral-100">
              {t.onboarding.title}
            </h2>
            <p className="mt-0.5 text-[11.5px] leading-relaxed text-neutral-500 dark:text-neutral-400">
              {t.onboarding.subtitle}
            </p>
          </div>
          <button
            type="button"
            onClick={() => void finish()}
            className="p-1 rounded-md text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-200 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="px-5 pb-4 space-y-2.5">
          <div className="rounded-lg border border-black/[0.09] dark:border-white/[0.10] p-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-neutral-800 dark:text-neutral-100">
                <BellRing className="w-3.5 h-3.5 text-[#007aff]" />
                {t.permissions.notificationsTitle}
              </div>
              <span
                className={`text-[11px] font-medium ${
                  notificationsOk
                    ? "text-emerald-600 dark:text-emerald-400"
                    : "text-neutral-500 dark:text-neutral-400"
                }`}
              >
                {notificationsOk
                  ? t.permissions.notificationsGranted
                  : report?.notifications === "denied"
                    ? t.permissions.notificationsDenied
                    : t.permissions.notificationsNotDetermined}
              </span>
            </div>
            <p className="mt-1 text-[11px] text-neutral-500 dark:text-neutral-400">
              {t.onboarding.notificationsBody}
            </p>
            <button
              type="button"
              onClick={() => void allowNotifications()}
              disabled={notificationsOk || busy}
              className="mt-2 h-6 px-2 rounded-md text-[11px] font-medium bg-[#007aff] text-white hover:bg-[#0066d6] disabled:opacity-40"
            >
              {t.onboarding.allowNotifications}
            </button>
          </div>

          <div className="rounded-lg border border-black/[0.09] dark:border-white/[0.10] p-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-neutral-800 dark:text-neutral-100">
                <ShieldCheck className="w-3.5 h-3.5 text-[#007aff]" />
                {t.permissions.browserAccess}
              </div>
              <span
                className={`text-[11px] font-medium ${
                  cookiesOk
                    ? "text-emerald-600 dark:text-emerald-400"
                    : "text-neutral-500 dark:text-neutral-400"
                }`}
              >
                {cookiesOk
                  ? t.permissions.statusGranted
                  : report?.full_disk_access === "denied"
                    ? t.permissions.statusDenied
                    : t.permissions.statusUnknown}
              </span>
            </div>
            <p className="mt-1 text-[11px] leading-relaxed text-neutral-500 dark:text-neutral-400">
              {t.onboarding.cookiesBody}
            </p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={() => void openPane("fda")}
                className="h-6 px-2 rounded-md text-[11px] font-medium bg-black/[0.05] dark:bg-white/[0.08] border border-black/10 dark:border-white/12 text-neutral-700 dark:text-neutral-200 hover:bg-black/[0.09] dark:hover:bg-white/[0.13]"
              >
                {t.onboarding.openFullDisk}
              </button>
              <button
                type="button"
                onClick={() => void revealAppBundle()}
                className="h-6 px-2 rounded-md text-[11px] font-medium bg-black/[0.05] dark:bg-white/[0.08] border border-black/10 dark:border-white/12 text-neutral-700 dark:text-neutral-200 hover:bg-black/[0.09] dark:hover:bg-white/[0.13]"
              >
                {t.onboarding.revealApp}
              </button>
            </div>
          </div>

          {error && (
            <p className="text-[11px] text-rose-600 dark:text-rose-400 break-words">{error}</p>
          )}
          <p className="text-[10.5px] text-neutral-400 dark:text-neutral-500">
            {t.onboarding.laterHint}
          </p>
        </div>

        <div className="px-5 py-3 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => void finish()}
            disabled={saving}
            className="h-7 px-3 rounded-md text-[12.5px] font-medium text-neutral-700 dark:text-neutral-200 bg-black/[0.05] dark:bg-white/[0.08] border border-black/10 dark:border-white/10 disabled:opacity-45"
          >
            {t.onboarding.skip}
          </button>
          <button
            type="button"
            onClick={() => void finish()}
            disabled={saving}
            className="h-7 px-3.5 rounded-md text-[12.5px] font-medium text-white bg-[#007aff] hover:bg-[#0066d6] disabled:opacity-45 shadow-xs"
          >
            {t.onboarding.done}
          </button>
        </div>
      </div>
    </div>
  );
}
