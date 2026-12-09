import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import { frenchError } from "./errors";
import { isAndroid } from "./platform";

const FIRST_MS = 4_000;
const EVERY_MS = 10 * 60_000;
const MIN_GAP_MS = 2 * 60_000;

/**
 * Keeps the Wear OS app up to date: the planning goes to the watch shortly after the start, every
 * 10 minutes while the app is open, and when it comes back to the front. `signedIn` gates it so
 * that nothing is requested before the sign-in. Only the Android app has a watch to talk to.
 */
export function useWatchSync(signedIn: boolean | null) {
  const last = useRef(0);
  const busy = useRef(false);

  const sync = useCallback(async (force = false): Promise<string | null> => {
    if (busy.current || (!force && Date.now() - last.current < MIN_GAP_MS)) return null;
    busy.current = true;
    try {
      await api.wearSync();
      last.current = Date.now();
      return null;
    } catch (e) {
      return frenchError(e);
    } finally {
      busy.current = false;
    }
  }, []);

  useEffect(() => {
    if (!isAndroid || signedIn !== true) return;
    const first = setTimeout(() => void sync(), FIRST_MS);
    const every = setInterval(() => void sync(), EVERY_MS);
    const onVisible = () => document.visibilityState === "visible" && void sync();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      clearTimeout(first);
      clearInterval(every);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [signedIn, sync]);

  return sync;
}

/** The watches connected now, for Paramètres › Montre. */
export function useWatches() {
  const [names, setNames] = useState<string[] | null>(null);
  const reload = useCallback(() => {
    api
      .wearWatches()
      .then(setNames)
      .catch(() => setNames([]));
  }, []);
  useEffect(() => reload(), [reload]);
  return { names, reload };
}
