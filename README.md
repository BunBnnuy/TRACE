![TRACE — QA / Capture. Tracie, a lavender bunny camera, follows a tiny ladybug.](docs/assets/banner.png)

# TRACE — Test Reproduction & AI Capture Engine

<img src="docs/assets/trace.png" align="right" width="116" alt="Tracie, the TRACE mascot">

TRACE is a Windows desktop app in development for QA teams. Its goal is to turn a test session into a bug report that another tester or AI agent can reproduce, complete with screenshots, user actions, and relevant application logs.

**Early prototype** · Windows · Rust · Tauri 2 · React · TypeScript

The desktop prototype can list, filter, refresh, and select open windows. It supports an explicit manual session (start, pause, resume, stop, and export) that records only left/right clicks on the selected window or its children with relative coordinates, monotonic time, and linked pre/post captures, plus an explicit one-off capture of the selected window. It also supports opt-in retroactive capture kept in memory, with explicit bug markers and voluntary save/discard. Unmarked history is discarded by default if the target window or process is lost while capturing; an explicit per-session opt-in can freeze a bounded RAM snapshot labeled `Cierre detectado` for explicit save or discard, without automatic file writes. Manual, one-off, and retroactive exports write a local bundle with PNG evidence, `session.json`, and `session.md` into a user-chosen folder. Continuous recording is not available yet.

<br clear="right">

## What happened just before the bug?

Suppose **Save** stays disabled after you edit a customer record. A screenshot shows the disabled button. To reproduce the bug, a developer may also need to know which field you edited, when you moved focus, and whether the form was still loading.

TRACE is being built to preserve that sequence. The planned workflow has three steps.

1. **Choose a window.** Start a manual recording for a known issue, or opt into a rolling buffer to save the moments before an unexpected one.
2. **Mark the bug.** Describe what you expected. Review the actions, screenshots, UI control states, and matching log entries around the marker.
3. **Share the incident.** Export a readable Markdown report with linked PNG evidence and structured JSON steps for automation.

![Tracie investigates a ladybug with a magnifying glass while a dotted path connects three captured application windows.](docs/assets/hero.png)

## TRACE and JUMP

[JUMP](https://github.com/BunBnnuy/JUMP) lets an AI agent interact with the Windows desktop. TRACE is designed to give that agent a record of what the tester did and what went wrong.

The two projects are independent. A tester will be able to prepare an incident without installing JUMP. On a separate test machine, a developer could give an agent the exported files and ask it to do the following.

> Reproduce the issue using JUMP. Check whether Save becomes enabled after the Name field loses focus. Attach a screenshot of the result and report any step you could not complete.

## Roadmap

| Area | Planned capabilities |
| --- | --- |
| Capture | Manual sessions, bug markers, and opt-in instant replay |
| Evidence | Before-and-after screenshots, Windows UI Automation data, and time-matched excerpts from selected application logs |
| Privacy | Local storage, sensitive-field masking, and review before sharing evidence with an AI provider |
| Reports | Markdown and JSON exports that distinguish observations, tester expectations, and AI hypotheses |
| AI integration | Adapters for installed AI command-line tools and a Model Context Protocol (MCP) server for external agents |
| Application coverage | Native Windows apps, WinForms, WPF, WinUI, Electron, Tauri, and browser-based applications |

## Run the desktop prototype

From a source checkout on Windows, install Node.js 22.12 or later, npm, Rust with the MSVC toolchain, and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
npm ci
npm run tauri dev
```

Open a second application, refresh the window list in TRACE, and select its window. Choose a local destination folder and either use **Sesión manual** (iniciar, pausar, reanudar, detener y exportar) to record left/right clicks on that target or **Captura puntual** to save a single screenshot. Both export a new `TRACE-…` subfolder with `session.json`, `session.md`, and the referenced PNGs. The current interface is in Spanish. Running `npm run dev` alone starts the web interface without the native Windows connection.

## Project status

TRACE is under active development. A permissive open-source license is planned. The specific license has not yet been selected.
