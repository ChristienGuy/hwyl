# Helm prototype — Slint

Throwaway settings window + HUD. The UI is in `.slint` markup (`ui/`) and the logic is in Rust (`src/main.rs`).

## Run

```sh
cargo run --release                     # settings window + tray icon, follows system appearance
cargo run --release -- --accessory      # no Dock icon (ActivationPolicy::Accessory)
cargo run --release -- --light|--dark   # force appearance (there's also an in-window system/light/dark switch)
cargo run --release -- --hud-test       # fire the LEFT ⅓ HUD 3s after launch (--delay N for N seconds)
cargo run --release -- --no-tray
cargo run --release -- --dark --hud next-display --snapshot screenshots   # render PNGs via Window::take_snapshot, then quit
HELM_MONO="Some Font" cargo run ...     # try a different mono family
```

## Versions

- slint / slint-build **1.19.1** (the latest on crates.io, checked 2026-12-22). Features: defaults + `unstable-winit-030` + `raw-window-handle-06`.
- Backend: winit 0.30.13. Renderer: femtovg (OpenGL), the default.
- rustc 1.100.1, macOS 27.0.1, Apple M4 Pro.
- `png` 0.18, only for the snapshot flag.

## Scores (1–5)

| | Score | Why |
|---|---|---|
| HUD non-activating | **5** | It worked with plain Slint and winit APIs and no objc2. Over 6 runs (3 regular, 3 `--accessory`), the frontmost app sampled every 50 ms never changed while the HUD was on screen (layer 3 = floating, ~1.05 s). `set_cursor_hittest(false)` → `setIgnoresMouseEvents`. |
| Native feel / text | **3** | Text is crisp and the system UI font is the default. But Slint renders its own pixels, so there's no vibrancy and no native controls, and system fonts aren't fully reachable: `"SF Mono"` / `"SF NS Mono"` don't resolve, so it fell back to Menlo. With the unresolved mono font, `✦` rendered as a tofu box. Under Menlo, fallback found it. |
| Styling the Quiet Tool look | **5** | `.slint` handled the look easily: a `Theme` global with light/dark tokens, a 2 px accent bar, outlined keycaps, mono labels, and animated toggle and fade. It took about 450 lines of markup in total, with no fights against the toolkit. Property animations (`animate opacity { duration: shown ? 120ms : 200ms }`) cover the HUD fade in one line. |
| Build time + size | **3** | Clean release build **76 s** wall (user 378 s) on a heavily loaded machine (load avg ~37, other prototypes compiling). Incremental: **5.0 s** after touching `main.rs`, **3.3 s** after touching `app.slint`. Release binary **14.1 MB** stripped. About 356 crates in the tree. |
| Dev ergonomics | **4** | Markup is compiled at build time to typed Rust (`set_label`, `on_preview`…), and compile errors are clear. The extras (winit access, event-loop builder, window-attribute hook) sit behind `unstable-winit-030`. Gotchas: a second `Window` or `SystemTrayIcon` component gets its own copy of globals, so I had to pass `dark` to the HUD by hand. Window-attribute hooks are global to all windows, not per window. |

## objc2 / unsafe

**0 lines.** Everything went through Slint and winit:
- `no-frame`, `always-on-top`, `background: transparent` in `.slint`. Slint creates winit windows with `with_transparent(true)`. The snapshot PNG has alpha 0 at the corners and the card at alpha 238.
- Position: `with_winit_window(|w| w.primary_monitor())` → `window.set_position(...)`. Places the HUD bottom-middle of the main display (observed at 646,692, 220×150 pt).
- Click-through: `with_winit_window(|w| w.set_cursor_hittest(false))`.
- Accessory: `BackendSelector::with_winit_event_loop_builder(EventLoop::with_user_event().with_activation_policy(Accessory))`.

Why it doesn't activate: Slint's `show()` → winit `set_visible(true)` → `makeKeyAndOrderFront`. That makes the window key but never calls `activateIgnoringOtherApps`, so the frontmost app stays put. If the real app needs a true `NSPanel` with `.nonactivatingPanel`, that's still objc2 work. Not needed here.

## Non-activation test (exact results)

The script is `scripts/focustest.sh` (build `scripts/front.swift` first with `swiftc -O scripts/front.swift -o scripts/front`). It launches the binary with `--delay 8`, runs `open -a TextEdit` at +5 s, then a Swift sampler logs `NSWorkspace.frontmostApplication` and the HUD window every 50 ms.

```
1797953496.015 front=TextEdit none
1797953497.874 front=TextEdit HUD(layer 3, 646,692 220x150)
1797953498.922 front=TextEdit none
app log: 497.823 HUD shown: LEFT ⅓ / 498.866 HUD hidden
```

In the other 5 runs (2 regular, 3 `--accessory`), `open -a TextEdit` didn't always win the foreground, because other agents were running their own focus tests at the same time. Whatever app was frontmost before the HUD (agent-workspace, helm-iced) was still frontmost during and after it in every run. **Helm never became frontmost.**

Startup note: from a background shell, the regular (non-accessory) build usually didn't activate on launch either. macOS's cooperative activation ignores `activateIgnoringOtherApps` here.

## Accessory / Dock and tray

- `--accessory` → `lsappinfo` reports `type="UIElement"` (no Dock icon). The regular build is `type="Foreground"`.
- `SystemTrayIcon` (one `Menu` with "Settings…" / "Quit Helm", SVG icon): it compiles and runs, and Slint's AppKit backend creates an `NSStatusItem` (`i-slint-core/items/system_tray/appkit.rs`). **I couldn't confirm it visually.** Screen Recording is denied, so `screencapture` fails. Accessibility is denied, so System Events can't read `menu bar 2`. CGWindowList shows no layer-25 status windows for any app on macOS 27. Check it by eye.

## Screenshots

`screencapture` is **blocked**: "could not create image from window/rect", because the terminal has no Screen Recording permission. The PNGs below are Slint's own `Window::take_snapshot()` renders at 2× from the live window (`--snapshot`). They show the real Slint output but not compositor effects such as the window shadow or the transparency over the desktop.

- `screenshots/settings-light.png`, `screenshots/settings-dark.png`
- `screenshots/hud-left-third-light.png`, `hud-left-third-dark.png`, `hud-left-half-dark.png`, `hud-maximise-dark.png`, `hud-next-display-dark.png`

## Memory

Idle RSS **~108–110 MB** (regular 110,336 KB → 108,992 KB after 26 s; accessory 109,392 → 107,984 KB). Most of it is the GL context and font collection.

## Fit for our own shadcn-style copy-in kit

Good fit. `ui/kit.slint` already is one: `Keycap`, `SectionLabel`, `StatusDot`, `Toggle`, `GhostButton`, `Segmented`. Each is a plain `.slint` component that reads tokens from one `Theme` global, and there's no Rust code per component. Copy-in distribution is just copying `.slint` files plus `theme.slint`, and `import { X } from "kit.slint"` works across folders. Composition goes through `@children`/slots, and two-way bindings (`checked <=> …`) keep APIs small.

Downsides: components are written in Slint's DSL, not Rust, so the kit can't use Rust generics or traits. Logic-heavy components need a callback back into Rust. The per-window copy of globals means each window has to sync theme state.

## Licence

Slint is triple-licensed: **GPL-3.0**, **Royalty-free 2.0** (free for proprietary *desktop/mobile/web* apps, but it requires attribution: an "About Slint" / AboutSlint widget or a badge in the app or on its website), or **paid commercial**. Embedded use needs the paid licence. A closed-source Helm would use Royalty-free 2.0 plus attribution.

## Problems hit

1. SF Mono isn't reachable by family name (`"SF Mono"`, `"SF NS Mono"` silently fall back). Glyph fallback then failed for `✦` (tofu). Used Menlo. A bundled font via `import "x.ttf"` would also work.
2. There's no Screen Recording permission, so I worked around it with `take_snapshot`. I didn't verify the tray icon or real on-desktop transparency and shadow by eye.
3. The window-attributes hook applies to every window. Per-window NSWindow tweaks would need `with_winit_window` after `show()`.
4. The renderer is OpenGL (femtovg) by default on macOS. Skia/Metal or wgpu are optional but add size and build time.
5. Build timings are inflated by four parallel prototype builds on the same machine.
