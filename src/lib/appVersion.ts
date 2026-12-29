import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import { APP_VERSION } from "../config";

/** Versión pública de respaldo para ejecución web/headless o si Tauri no responde. */
export const FALLBACK_APP_VERSION = APP_VERSION;

export async function resolveAppVersion(
  readVersion: () => Promise<string> = getVersion,
): Promise<string> {
  if (!isTauri()) {
    return FALLBACK_APP_VERSION;
  }

  try {
    const version = await readVersion();
    if (typeof version === "string" && version.trim().length > 0) {
      return version.trim();
    }
  } catch {
    // Web/headless o puente nativo no disponible: se mantiene el respaldo.
  }

  return FALLBACK_APP_VERSION;
}

export function useAppVersion(): string {
  const [version, setVersion] = useState(FALLBACK_APP_VERSION);

  useEffect(() => {
    let cancelled = false;
    void resolveAppVersion().then((resolved) => {
      if (!cancelled) {
        setVersion(resolved);
      }
    });
    return () => {
      cancelled = true;
    };
  }, []);

  return version;
}
