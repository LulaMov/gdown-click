import { AlertTriangle, CheckCircle2, Loader2, RefreshCw, Terminal } from "lucide-react";
import type { Messages } from "../i18n";
import type { SetupStatus } from "../types";

interface SetupModalProps {
  status: SetupStatus;
  t: Messages;
  onRetry: () => void;
}

/**
 * Primeira execução: enquanto o app cria o venv do gdown a partir do runtime embutido, a janela
 * mostra o progresso em vez de deixar o usuário com um "gdown não encontrado".
 */
export function SetupModal({ status, t, onRetry }: SetupModalProps) {
  const failed = Boolean(status.error);
  const fallbackPhase = status.ready ? "done" : failed ? "error" : "checking";
  const phaseText =
    t.setup.phases[status.phase] ?? t.setup.phases[fallbackPhase] ?? status.phase;
  const tail = status.lines.slice(-8);

  return (
    <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/45 backdrop-blur-[2px] p-4">
      <div className="w-full max-w-md rounded-2xl bg-white dark:bg-[#262628] border border-black/15 dark:border-white/15 shadow-2xl overflow-hidden">
        <div className="px-5 pt-5 pb-3 flex items-start gap-3">
          <div
            className={`p-2 rounded-xl shrink-0 ${
              failed
                ? "bg-rose-500/12 text-rose-500"
                : "bg-[#007aff]/12 text-[#007aff]"
            }`}
          >
            {failed ? (
              <AlertTriangle className="w-5 h-5" />
            ) : status.ready ? (
              <CheckCircle2 className="w-5 h-5" />
            ) : (
              <Loader2 className="w-5 h-5 animate-spin" />
            )}
          </div>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold text-neutral-900 dark:text-neutral-100">
              {t.setup.title}
            </h2>
            <p className="mt-0.5 text-[11.5px] leading-relaxed text-neutral-500 dark:text-neutral-400">
              {status.ready ? t.setup.phases.done ?? status.phase : t.setup.subtitle}
            </p>
          </div>
        </div>

        <div className="px-5 pb-4 space-y-2.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[12px] font-medium text-neutral-800 dark:text-neutral-200">
              {phaseText}
            </span>
            <span className="text-[10.5px] font-mono text-neutral-400 truncate max-w-[55%]">
              {status.venv}
            </span>
          </div>

          <div className="h-1 rounded-full bg-black/[0.07] dark:bg-white/[0.10] overflow-hidden">
            <div
              className={`h-full rounded-full bg-[#007aff] transition-[width] duration-500 ${
                status.ready ? "w-full" : failed ? "w-1/3 opacity-40" : "w-2/3 animate-pulse"
              }`}
            />
          </div>

          {tail.length > 0 && (
            <div className="rounded-lg bg-black/[0.04] dark:bg-black/35 border border-black/[0.07] dark:border-white/[0.08] p-2.5">
              <div className="flex items-center gap-1.5 text-[10px] uppercase tracking-wide text-neutral-400 mb-1">
                <Terminal className="w-3 h-3" />
                {t.setup.logLabel}
              </div>
              <pre className="max-h-24 overflow-y-auto text-[10.5px] leading-relaxed font-mono text-neutral-600 dark:text-neutral-300 whitespace-pre-wrap break-all">
                {tail.join("\n")}
              </pre>
            </div>
          )}

          {failed && (
            <p className="text-[11px] leading-relaxed text-rose-600 dark:text-rose-400">
              {t.setup.errorHint}
              {status.error ? ` (${status.error})` : ""}
            </p>
          )}

          {status.warnings.length > 0 && (
            <ul className="space-y-1">
              {status.warnings.map((warning) => (
                <li
                  key={warning}
                  className="text-[10.5px] leading-relaxed text-amber-700 dark:text-amber-400"
                >
                  {warning}
                </li>
              ))}
            </ul>
          )}
        </div>

        {failed && (
          <div className="px-5 py-3 bg-black/[0.025] dark:bg-white/[0.025] border-t border-black/[0.08] dark:border-white/[0.08] flex items-center justify-end">
            <button
              type="button"
              onClick={onRetry}
              disabled={status.running}
              className="h-7 px-3 inline-flex items-center gap-1.5 rounded-md text-[12px] font-medium bg-white dark:bg-white/10 border border-black/15 dark:border-white/15 text-neutral-800 dark:text-neutral-100 disabled:opacity-50"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${status.running ? "animate-spin" : ""}`} />
              {t.setup.retry}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
