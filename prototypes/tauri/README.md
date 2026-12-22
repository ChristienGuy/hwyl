# Helm UI prototype: Tauri v2 (control baseline)

Throwaway. Settings window and HUD built on Tauri 2 with a plain static HTML/CSS/JS frontend: no npm, no bundler, no Tauri CLI.

## Run

```sh
cd prototypes/tauri
cargo build --release
./target/release/helm-tauri                 # settings window + tray, NSPanel HUD
./target/release/helm-tauri --hud=window    # HUD as a plain Tauri window (no NSPanel)
./target/release/helm-tauri --hud-test      # fires "LEFT ⅓" HUD 3s after launch (focus test)
./target/release/helm-tauri --theme=dark    # force appearance (also: segmented control top-right)
./target/release/helm-tauri --snapshot=DIR  # debug: write light/dark/HUD PNGs via WKWebView.takeSnapshot
./target/release/helm-tauri --no-settings   # start hidden (tray only)
```

Closing the settings window hides it. Reopen or quit from the tray (◇ icon: "Helm Settings…", "Quit Helm").

Files: `src/main.rs` (app, HUD, tray, commands), `src/snapshot.rs` (debug-only screenshot helper), `dist/` (index.html, style.css, app.js, hud.html), `tauri.conf.json`, `capabilities/default.json`.

## Versions

- tauri **2.13.1** (latest 2.x, verified with `cargo info`; crates.io now also lists `3.0.0-alpha.7`), tauri-build 2.x, wry 0.58.2, tao 0.38.0
- tauri-nspanel **2.1.1** (crates.io; it depends on objc2 0.6 / objc2-app-kit 0.3)
- rustc / cargo 1.100.1, macOS 27.0.1, Apple M4 Pro (12 cores)

## Scores (1–5)

| | Score | Why |
|---|---|---|
| 1. HUD non-activating | **4** | Neither HUD variant made Helm frontmost in any of 4 runs: tauri-nspanel `NSPanel` (borderless + `nonactivating_panel`, `can_become_key_window: false`, `no_activate`) and a plain `WebviewWindow` (`focusable(false)`, `focused(false)`, `always_on_top`) + `ActivationPolicy::Accessory`. Not a 5: the test desktop was noisy, the HUD was never seen on screen (only window-server state and an in-process snapshot), and the bare binary is briefly frontmost for ~80ms at launch, before the policy switches to Accessory. |
| 2. Native feel / text rendering | **3** | WebKit text is crisp, and `-apple-system` / `ui-monospace` resolve to SF Pro / SF Mono, so the type looks right. It is still a web page: no native controls, and selection, cursor and focus behaviour need CSS (`user-select:none`, `cursor:default`). Each window also costs a WebContent process. |
| 3. Styling the Quiet Tool look | **5** | About 150 lines of CSS covered everything: tokens, `prefers-color-scheme` dark mode, `color-mix`, keycaps, the 2px accent bar, and a keyframed HUD fade (120 / 700 / 200ms). Easiest of any toolkit, by a distance. |
| 4. Build time, size, memory | **3** | Clean release build 99s. Incremental release 13.5s (thin LTO dominates); incremental debug 0.7s. Binary 6.6 MB stripped. Idle memory is the weak point: **232 MB summed RSS** over 5 processes (about 81 MB phys_footprint). See the numbers below. |
| 5. Dev ergonomics | **4** | Compiled on the first attempt. `invoke` and `emit_to` are trivial, and the nspanel builder API is pleasant. Downsides: two languages, and without the Tauri CLI and `devUrl` there is no hot reload (assets are embedded, so each change is a rebuild). The tray API is fine apart from one deprecation (`icon_as_template` → `icon_templated`). |

## Numbers

Concurrent sibling builds were running on the same machine, so these timings are noisy.

- `cargo build --release`, clean (crates already downloaded): **99.2s** real (237s user), 232 crates
- Incremental release after `touch src/main.rs`: **13.4–13.6s** (`lto = "thin"`, `codegen-units = 4`)
- Clean debug: 29.4s. Incremental debug: **0.7s**
- Release binary (`strip = true`): **6,957,344 B ≈ 6.6 MB**. `target/` is 1.1 GB.
- Idle memory, 10–15s after launch with the settings window open and the HUD created but hidden:

  | process | RSS | phys_footprint |
  |---|---|---|
  | helm-tauri | 105 MB | 29 MB |
  | com.apple.WebKit.WebContent (settings) | 53 MB | 20 MB |
  | com.apple.WebKit.WebContent (HUD) | 29 MB | 13 MB |
  | com.apple.WebKit.GPU | 30 MB | 13 MB |
  | com.apple.WebKit.Networking | 15 MB | 6 MB |
  | **total** | **232 MB** | **≈81 MB** |

## Focus test (non-activation)

Script: `focustest2.sh`, kept in the session scratchpad and not part of the repo. It launches `helm-tauri --hud-test`, runs `open -a TextEdit` after 1s, and then polls in two ways:
- `osascript … frontmost` every ~0.1s
- an `NSWorkspace.frontmostApplication` transition logger every 20ms

During the HUD (`hud_onscreen=1` from `CGWindowListCopyWindowInfo`), it checks which app is frontmost.

| run | HUD impl | settings window | Helm frontmost while HUD visible? |
|---|---|---|---|
| 1 | NSPanel | hidden | **no** |
| 2 | plain Tauri window | hidden | **no** |
| 3 | NSPanel | shown | **no** |
| 4 | plain Tauri window | shown | **no** |

Caveat: sibling prototypes and the agent-workspace app kept taking frontmost during the runs (`helm-iced`, `helm-slint`, `agent-workspace` all show up in the transition log). So "frontmost didn't change" is not cleanly provable here. What is shown is that **helm-tauri never appeared as frontmost at any point after its launch blip**, including the HUD show and hide. The only Helm activation is at process start (t≈0.15–0.28s), before `setup()` switches to Accessory. An `LSUIElement` Info.plist in a real bundle would remove that.

Not tested: whether the HUD takes key status from Helm's own settings window when Helm is the active app.

## objc2 / unsafe lines

- **Product code: 0 lines.** tauri-nspanel wraps all the NSPanel work: class swizzle, style mask, collection behaviour, level, ignoresMouseEvents, clear background. The plain-window HUD variant needs no objc either: `focusable(false)` plus `set_ignore_cursor_events(true)` were enough.
- **Debug-only: 1 `unsafe` block, about 10 `msg_send!` / block lines** (`src/snapshot.rs`). This calls `WKWebView.takeSnapshotWithConfiguration` and writes the PNG, and exists only because `screencapture` was blocked.

## Accessory / tray

- `app.set_activation_policy(ActivationPolicy::Accessory)` works: no Dock icon and no app menu once it applies.
- Tray via `TrayIconBuilder`, with a template PNG icon and a 2-item menu ("Helm Settings…", "Quit Helm") on left click. It built and ran without errors. I couldn't confirm it visually or click it, because screen capture was unavailable.

## Fit for our own shadcn-style copy-in component kit

Good for a *web* kit, bad for a *Rust* kit:
- shadcn's model (copy-in source files, tokens in CSS variables) maps directly onto `dist/`. You could literally use shadcn/ui with a React + Vite frontend, or copy-in plain HTML/CSS components.
- The components would be TS/CSS rather than Rust. A Rust UI kit with shadcn-style distribution would not exist here; Rust is only the shell (window, HUD, tray, hotkeys).
- If the point of building our own kit is "Rust all the way down", Tauri fails that goal.

## Problems hit

1. **`screencapture` blocked.** Both `-l <id>` and full-screen captures failed ("could not create image", no Screen Recording permission in the agent shell). Workaround: the in-process `WKWebView.takeSnapshot` (`--snapshot=DIR`). That captures web content only, with no titlebar or real desktop behind the HUD. The HUD PNGs keep alpha, so they look greyish in viewers that composite onto grey.
2. **Noisy focus-test environment.** Parallel agents open their own apps; see the focus-test caveat above.
3. **Brief activation at launch** of the bare binary, before Accessory applies (see above).
4. Minor: `TrayIconBuilder::icon_as_template` is deprecated in 2.13; switched to `icon_templated`.
5. `generate_context!` needs at least one icon file, so placeholder PNGs live in `icons/`.

## Screenshots

`screenshots/`, all WKWebView snapshots at 2x:
- `settings-light.png`, `settings-dark.png`: dark is forced with `window.set_theme(Dark)`, and the page follows through `prefers-color-scheme`. This shows system-appearance following works.
- `hud-left-third.png` (violet region), `hud-next-display.png` (amber, display move): both captured ~450ms into the animation.
