import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";

const w = window as any;

type LayoutCheck = { name: string; ok: boolean; detail: string };

function nextFrame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

async function waitFor<T>(
  predicate: () => T | null | undefined | false,
  message: string,
  timeoutMs = 6000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      throw new Error(`Tiempo de espera agotado: ${message}`);
    }
    await tick(20);
  }
}

function rectOf(element: Element) {
  const rect = element.getBoundingClientRect();
  return {
    left: rect.left,
    top: rect.top,
    right: rect.right,
    bottom: rect.bottom,
    width: rect.width,
    height: rect.height,
  };
}

function isInside(inner: ReturnType<typeof rectOf>, outer: ReturnType<typeof rectOf>, tolerance = 0.75): boolean {
  return (
    inner.width > 0 &&
    inner.height > 0 &&
    inner.left >= outer.left - tolerance &&
    inner.right <= outer.right + tolerance &&
    inner.top >= outer.top - tolerance &&
    inner.bottom <= outer.bottom + tolerance
  );
}

function isActuallyHit(element: Element): boolean {
  const rect = element.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return false;
  const x = rect.left + rect.width / 2;
  const y = rect.top + rect.height / 2;
  if (x < 0 || y < 0 || x > window.innerWidth || y > window.innerHeight) return false;
  const hit = document.elementFromPoint(x, y);
  return hit !== null && (hit === element || element.contains(hit));
}

function isDisplayed(element: Element): boolean {
  const style = getComputedStyle(element);
  return (
    style.display !== "none" &&
    style.visibility !== "hidden" &&
    Number(style.opacity) > 0 &&
    element.getBoundingClientRect().width > 0 &&
    element.getBoundingClientRect().height > 0
  );
}

function sidebarElements() {
  const sidebar = document.querySelector<HTMLElement>(".sidebar");
  const nav = document.querySelector<HTMLElement>(".app-nav");
  const journey = document.querySelector<HTMLElement>(".journey");
  const scope = document.querySelector<HTMLElement>(".scope-card");
  const footer = document.querySelector<HTMLElement>(".sidebar__footer");
  const status = document.querySelector<HTMLElement>(".statusbar__right");
  const navButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item"));
  if (!sidebar || !nav || !journey || !scope || !footer || !status || navButtons.length !== 4) {
    throw new Error("No se encontró la estructura completa del Sidebar/StatusBar");
  }
  return { sidebar, nav, journey, scope, footer, status, navButtons };
}

function footerVersionText(): string {
  const { footer } = sidebarElements();
  return (footer.querySelector("span:first-child")?.textContent ?? "").replace(/\s+/g, " ").trim();
}

function statusVersionText(): string {
  const { status } = sidebarElements();
  return (status.textContent ?? "").replace(/\s+/g, " ").trim();
}

function keyboardState() {
  const { sidebar, navButtons, footer } = sidebarElements();
  const sidebarRect = rectOf(sidebar);
  const footerRect = rectOf(footer);
  const active = document.activeElement as HTMLElement | null;
  const activeIndex = active ? navButtons.indexOf(active as HTMLButtonElement) : -1;
  return {
    activeIndex,
    activeTitle: active?.querySelector(".app-nav__title")?.textContent?.trim() ?? null,
    activeTag: active?.tagName ?? null,
    activeInsideSidebar: active ? isInside(rectOf(active), sidebarRect) : false,
    activeHit: active ? isActuallyHit(active) : false,
    sidebarScrollTop: sidebar.scrollTop,
    sidebarScrollHeight: sidebar.scrollHeight,
    sidebarClientHeight: sidebar.clientHeight,
    footerInside: isInside(footerRect, sidebarRect),
    footerHit: isActuallyHit(footer),
    footerVersion: footerVersionText(),
    statusVersion: statusVersionText(),
    activeNavTitle: document.querySelector<HTMLElement>(".app-nav__item[aria-current='page'] .app-nav__title")?.textContent?.trim() ?? null,
    topbarActive: document.querySelector<HTMLElement>(".topbar__crumb[aria-current='page']")?.textContent?.trim() ?? null,
    viewport: { width: window.innerWidth, height: window.innerHeight },
  };
}

async function runDomChecks() {
  const checks: LayoutCheck[] = [];
  const check = (name: string, ok: boolean, detail = "") => {
    checks.push({ name, ok, detail });
  };
  const { sidebar, nav, journey, scope, footer, navButtons } = sidebarElements();
  const expected = new URLSearchParams(window.location.search).get("viewport") ?? "";
  const [expectedWidth, expectedHeight] = expected.split("x").map(Number);

  await waitFor(
    () => footerVersionText() === "TRACE 0.1.1" && statusVersionText() === "TRACE 0.1.1 · Windows",
    "versión 0.1.1 en Sidebar y StatusBar",
  );
  await nextFrame();

  check(
    "viewport real esperado",
    Number.isFinite(expectedWidth) &&
      Number.isFinite(expectedHeight) &&
      window.innerWidth === expectedWidth &&
      window.innerHeight === expectedHeight,
    `inner=${window.innerWidth}x${window.innerHeight} esperado=${expected}`,
  );

  const sidebarRect = rectOf(sidebar);
  const style = getComputedStyle(sidebar);
  const needsScroll = sidebar.scrollHeight > sidebar.clientHeight + 1;
  check(
    "sidebar visible y a altura completa",
    isDisplayed(sidebar) &&
      Math.abs(sidebarRect.top) <= 1 &&
      Math.abs(sidebarRect.bottom - window.innerHeight) <= 1,
    `rect=${JSON.stringify(sidebarRect)} display=${style.display}`,
  );
  check(
    "scroll vertical disponible si el contenido desborda",
    !needsScroll ||
      ((style.overflowY === "auto" || style.overflowY === "scroll") &&
        sidebar.scrollHeight > sidebar.clientHeight + 1),
    `overflowY=${style.overflowY} scrollHeight=${sidebar.scrollHeight} clientHeight=${sidebar.clientHeight}`,
  );
  check(
    "sin desplazamiento horizontal visible en sidebar",
    style.overflowX === "hidden" || style.overflowX === "clip",
    `overflowX=${style.overflowX} scrollWidth=${sidebar.scrollWidth} clientWidth=${sidebar.clientWidth}`,
  );

  sidebar.scrollTop = 0;
  await nextFrame();
  for (const [index, button] of navButtons.entries()) {
    const label = button.querySelector(".app-nav__title")?.textContent?.trim() ?? String(index);
    check(
      `navegación visible y clicable arriba (${label})`,
      isDisplayed(button) &&
        isInside(rectOf(button), rectOf(sidebar)) &&
        isActuallyHit(button) &&
        button.tabIndex === 0 &&
        !button.disabled &&
        button.type === "button",
      `rect=${JSON.stringify(rectOf(button))} focusable=${button.tabIndex === 0}`,
    );
  }

  const navRect = rectOf(nav);
  const journeyRect = rectOf(journey);
  const scopeRect = rectOf(scope);
  const footerRect = rectOf(footer);
  check(
    "secciones del sidebar sin solaparse (nav/journey/scope/footer)",
    navRect.bottom <= journeyRect.top + 1 &&
      journeyRect.bottom <= scopeRect.top + 1 &&
      scopeRect.bottom <= footerRect.top + 1,
    JSON.stringify({ navRect, journeyRect, scopeRect, footerRect }),
  );

  sidebar.scrollTop = sidebar.scrollHeight;
  await nextFrame();
  await nextFrame();
  const bottomRect = rectOf(sidebar);
  check(
    "scroll alcanza el final si hay desbordamiento",
    !needsScroll || sidebar.scrollTop > 0,
    `needsScroll=${needsScroll} scrollTop=${sidebar.scrollTop}`,
  );
  const footerRectAtBottom = rectOf(footer);
  check(
    "pie/versión visibles, dentro del sidebar y sin taparse al final del scroll",
    isDisplayed(footer) &&
      isInside(footerRectAtBottom, bottomRect) &&
      isInside(rectOf(scope), bottomRect) &&
      isActuallyHit(footer) &&
      footerVersionText() === "TRACE 0.1.1" &&
      statusVersionText() === "TRACE 0.1.1 · Windows",
    JSON.stringify({
      footerRect: footerRectAtBottom,
      sidebarRect: bottomRect,
      footerVersion: footerVersionText(),
      statusVersion: statusVersionText(),
      scopeRect: rectOf(scope),
    }),
  );

  const metrics = {
    viewport: `${window.innerWidth}x${window.innerHeight}`,
    sidebarWidth: Math.round(sidebarRect.width),
    sidebarHeight: Math.round(sidebarRect.height),
    clientHeight: sidebar.clientHeight,
    scrollHeight: sidebar.scrollHeight,
    maxScrollTop: sidebar.scrollHeight - sidebar.clientHeight,
    overflowX: style.overflowX,
    overflowY: style.overflowY,
    scrollTopAtBottom: Math.round(sidebar.scrollTop),
    footerAtBottom: {
      top: Math.round(footerRectAtBottom.top),
      bottom: Math.round(footerRectAtBottom.bottom),
      left: Math.round(footerRectAtBottom.left),
      right: Math.round(footerRectAtBottom.right),
    },
    footerVersion: footerVersionText(),
    statusVersion: statusVersionText(),
  };

  // Foco programático desde el final del scroll: el navegador debe revelar el botón enfocado.
  for (const [index, button] of navButtons.entries()) {
    button.focus();
    await nextFrame();
    const activeOk = document.activeElement === button;
    const visibleOk = activeOk && isInside(rectOf(button), rectOf(sidebar));
    check(
      `foco puede revelar navegación (${button.querySelector(".app-nav__title")?.textContent?.trim() ?? index})`,
      activeOk && visibleOk,
      `active=${activeOk} rect=${JSON.stringify(rectOf(button))} sidebarScrollTop=${sidebar.scrollTop}`,
    );
  }

  const failed = checks.filter((item) => !item.ok);
  return {
    passed: checks.length - failed.length,
    failed: failed.length,
    checks,
    errors: failed.map((item) => `${item.name}: ${item.detail}`),
    metrics,
  };
}

async function mount() {
  const rootElement = document.getElementById("root");
  if (!rootElement) throw new Error("Falta #root");
  w.__TRACE_MOCK__ = { isTauri: true, appVersion: "0.1.1" };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_VERSION_CALLS__ = [];
  let root: Root | null = createRoot(rootElement);
  root.render(<App />);
  await waitFor(() => Boolean(document.querySelector(".sidebar") && document.querySelector(".statusbar")), "montaje de la app");
  await waitFor(
    () => footerVersionText() === "TRACE 0.1.1" && statusVersionText() === "TRACE 0.1.1 · Windows",
    "versión 0.1.1 visible",
  );
  await nextFrame();
  w.__TRACE_SIDEBAR_KEYBOARD__ = {
    reset() {
      const { sidebar, navButtons } = sidebarElements();
      sidebar.scrollTop = 0;
      (document.activeElement as HTMLElement | null)?.blur();
      for (const button of navButtons) {
        button.removeAttribute("data-test-focus");
      }
      return keyboardState();
    },
    state: keyboardState,
  };
  w.__runSidebarLayoutDomChecks = runDomChecks;
  w.__TRACE_LAYOUT_READY__ = true;
}

void mount();
