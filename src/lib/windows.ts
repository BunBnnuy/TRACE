import type { WindowInfo } from "../types";

/** Minúsculas y sin diacríticos para que «cancion» encuentre «canción». */
export function normalizeForSearch(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .trim();
}

export function filterWindows(windows: WindowInfo[], query: string): WindowInfo[] {
  const normalizedQuery = normalizeForSearch(query);
  if (!normalizedQuery) {
    return windows;
  }

  const terms = normalizedQuery.split(/\s+/).filter(Boolean);
  return windows.filter((window) => {
    const haystack = normalizeForSearch(
      [window.title, window.processName ?? "", `pid ${window.processId}`, window.handle].join(" "),
    );
    return terms.every((term) => haystack.includes(term));
  });
}

export function getProcessLabel(window: WindowInfo): string {
  return window.processName ?? "Proceso no disponible";
}

export function getWindowInitials(window: Pick<WindowInfo, "processName" | "title">): string {
  const source = (window.processName ?? window.title).replace(/\.exe$/i, "").trim();
  const tokens = source.split(/[\s._\-()]+/).filter(Boolean);
  const firstToken = Array.from(tokens[0] ?? source);

  if (tokens.length > 1) {
    const secondToken = Array.from(tokens[1] ?? "");
    const initials = `${firstToken[0] ?? ""}${secondToken[0] ?? ""}`.toLocaleUpperCase("es");
    return initials || "?";
  }

  return firstToken.slice(0, 2).join("").toLocaleUpperCase("es") || "?";
}

/** Tono estable por proceso para identificar visualmente cada aplicación. */
export function getAppTone(window: Pick<WindowInfo, "processName" | "title">): number {
  const source = window.processName ?? window.title;
  let hash = 0;
  for (const character of source) {
    hash = (hash * 31 + (character.codePointAt(0) ?? 0)) >>> 0;
  }
  return hash % 6;
}

export function formatTime(date: Date): string {
  return new Intl.DateTimeFormat("es-ES", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  }).format(date);
}

export function formatWindowDimensions(window: WindowInfo): string {
  if (window.isMinimized || window.width <= 0 || window.height <= 0) {
    return "No disponible";
  }
  return `${window.width} × ${window.height} px`;
}

export function getWindowStateLabel(window: WindowInfo): string {
  if (window.isMinimized) {
    return "Minimizada";
  }
  if (window.isForeground) {
    return "En primer plano";
  }
  return "Visible";
}
