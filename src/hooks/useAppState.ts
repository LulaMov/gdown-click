import { useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getState, readClipboardText, setLanguage } from "../lib/tauri";
import type { Lang, Snapshot } from "../types";

const LANG_KEY = "gdown-click-lang";

function initialLang(): Lang {
  try {
    const saved = localStorage.getItem(LANG_KEY);
    if (saved === "pt" || saved === "en") return saved;
  } catch {
    // ignore storage failures
  }
  return navigator.language.toLowerCase().startsWith("pt") ? "pt" : "en";
}

interface UseAppStateOptions {
  onMenuNewDownload: () => void;
  onMenuOpenSettings: () => void;
  onMenuPasteLink: (text: string) => void;
}

export function useAppState({
  onMenuNewDownload,
  onMenuOpenSettings,
  onMenuPasteLink,
}: UseAppStateOptions) {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [lang, setLangState] = useState<Lang>(initialLang);

  const callbacksRef = useRef({
    onMenuNewDownload,
    onMenuOpenSettings,
    onMenuPasteLink,
  });
  callbacksRef.current = {
    onMenuNewDownload,
    onMenuOpenSettings,
    onMenuPasteLink,
  };

  const changeLang = useCallback((next: Lang) => {
    setLangState(next);
    try {
      localStorage.setItem(LANG_KEY, next);
    } catch {
      // ignore
    }
    void setLanguage(next).catch(() => {});
  }, []);

  const refresh = useCallback(async () => {
    try {
      const snap = await getState();
      setSnapshot(snap);
    } catch {
      // ignore during startup
    }
  }, []);

  useEffect(() => {
    void setLanguage(lang).catch(() => {});
  }, [lang]);

  useEffect(() => {
    void refresh();

    let mounted = true;
    const unlisteners: UnlistenFn[] = [];

    async function setupListeners() {
      const u1 = await listen<Snapshot>("state-updated", (event) => {
        if (mounted) setSnapshot(event.payload);
      });
      const u2 = await listen("menu-new-download", () => {
        if (mounted) callbacksRef.current.onMenuNewDownload();
      });
      const u3 = await listen("menu-open-settings", () => {
        if (mounted) callbacksRef.current.onMenuOpenSettings();
      });
      const u4 = await listen("menu-paste-link", async () => {
        if (!mounted) return;
        const text = await readClipboardText();
        if (mounted) callbacksRef.current.onMenuPasteLink(text);
      });
      unlisteners.push(u1, u2, u3, u4);
    }

    void setupListeners();

    return () => {
      mounted = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [refresh]);

  return {
    snapshot,
    setSnapshot,
    lang,
    changeLang,
    refresh,
  };
}
