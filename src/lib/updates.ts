import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { frenchError } from "./errors";
import type { UpdateInfo } from "./types";

const SKIPPED = "epiplan.update.skipped";
const FIRST_CHECK_MS = 8_000;
const EVERY_MS = 6 * 3_600_000;

function skipped(): string | null {
  try {
    return localStorage.getItem(SKIPPED);
  } catch {
    return null;
  }
}

export type InstallState =
  | { step: "idle" }
  | { step: "installing"; done: number; total: number }
  | { step: "handed" } // Android / iPhone: the system or SideStore takes over
  | { step: "error"; message: string };

/**
 * New versions: a check shortly after the start and then every few hours (when `auto`), a manual
 * check, and the install. `update` is what the popup shows: a version the user chose to skip
 * stays hidden for the automatic checks, not for a manual one.
 */
export function useUpdates(auto: boolean) {
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [install, setInstall] = useState<InstallState>({ step: "idle" });
  const [checking, setChecking] = useState(false);
  const busy = useRef(false);

  const check = useCallback(async (manual: boolean): Promise<"found" | "none" | "error"> => {
    if (busy.current) return "none";
    busy.current = true;
    setChecking(true);
    try {
      const found = await api.updateCheck();
      if (found && (manual || found.version !== skipped())) {
        setInstall({ step: "idle" });
        setUpdate(found);
        return "found";
      }
      return "none";
    } catch {
      return "error";
    } finally {
      busy.current = false;
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    if (!auto) return;
    const first = setTimeout(() => void check(false), FIRST_CHECK_MS);
    const every = setInterval(() => void check(false), EVERY_MS);
    return () => {
      clearTimeout(first);
      clearInterval(every);
    };
  }, [auto, check]);

  useEffect(() => {
    const unlisten = listen<{ done: number; total: number }>("update-progress", (e) =>
      setInstall((s) => (s.step === "installing" ? { step: "installing", ...e.payload } : s)),
    );
    return () => void unlisten.then((f) => f()).catch(() => undefined);
  }, []);

  const start = useCallback(async () => {
    setInstall({ step: "installing", done: 0, total: 0 });
    try {
      await api.updateInstall();
      // Linux restarts the app by itself; on a phone the system installer or SideStore now has it.
      setInstall({ step: "handed" });
    } catch (e) {
      setInstall({ step: "error", message: frenchError(e) });
    }
  }, []);

  const later = useCallback(() => setUpdate(null), []);
  const skip = useCallback(() => {
    if (update) {
      try {
        localStorage.setItem(SKIPPED, update.version);
      } catch {
        /* the popup comes back next time: harmless */
      }
    }
    setUpdate(null);
  }, [update]);

  return { update, install, checking, check, start, later, skip };
}
