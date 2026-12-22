# Helm UI prototype — Iced

Throwaway prototype: settings window + non-activating HUD, fake data only.

## Run

```sh
cargo run --release                     # settings window, follows system appearance
cargo run --release -- --light          # force light (also --dark); "auto/light/dark" control in the header
cargo run --release -- --accessory      # no Dock icon (NSApp activation policy = accessory)
cargo run --release -- --hud-test [--hud-delay N]   # fire LEFT ⅓ HUD after N s (default 3) without clicking
cargo run --release -- --no-settings    # daemon with no window (menu-bar style)
cargo run --release -- --light --shot-settings out.png   # in-app screenshot of settings (iced window::screenshot)
cargo run --release -- --hud-test --shot-hud out.png      # in-app screenshot of the HUD mid-hold
```

## Versions

- iced **0.14.0** (latest on crates.io; iced_widget 0.14.2, iced_winit 0.14.1, winit 0.30.13), features `wgpu, tiny-skia, crisp, thread-pool, tokio, advanced` (default features off).
- objc2 0.6, objc2-app-kit 0.3.2, tokio 1 (timers), png 0.17 (screenshot dump).
- rustc 1.100.1, macOS 27 (Darwin 27.0.0), Apple Silicon, Retina 1512×982 logical.

## How it's built

- `iced::daemon` (multi-window, keeps running with zero windows) — settings window opened at boot via `window::open`; HUD opened per preview and closed after its fade.
- HUD: `window::Settings { decorations: false, transparent: true, level: AlwaysOnTop, position: SpecificWith(bottom-middle), size 220×150 }`, then `window::enable_mouse_passthrough` (winit → `setIgnoresMouseEvents`). Transparent background via a per-window theme whose palette background is `TRANSPARENT` (`.style()` isn't per-window, `.theme()` is).
- Fade: `iced::Animation<bool>` (120ms ease-out in, 700ms hold, 200ms ease-in out) driven by `window::frames()` subscription only while a HUD exists; alpha multiplied into every HUD colour.
- System appearance: `iced::system::theme()` + `system::theme_changes()`; forced mode overrides.
- Design tokens are a plain `Tokens` struct (`src/tokens.rs`); every widget is styled with closures.

## Results

| | |
|---|---|
| Clean release build | **54.5 s** (machine load avg ~12 from 3 sibling prototypes building; first build 48.3 s) |
| Incremental release rebuild (touch main.rs) | **2.1–4.2 s** |
| Clean / incremental dev build | 34.5 s / 1.0 s |
| Release binary (stripped) | **8.5 MB** (8,526,624 B) |
| Idle RSS | **~95 MB** settings open; ~97 MB after a HUD; **~64 MB** with no windows |
| objc2 / unsafe | **4 lines** of objc2 (`src/mac.rs`, accessory policy), **0 `unsafe`** |
| HUD placement | measured 220×150 at x=646,y=692 on 1512×982 → centred, 140pt above bottom, window layer 3 (floating) |

### Non-activation (focus) test — PASS

Script: launch helm-iced (regular policy, settings window open), `open -a TextEdit`, HUD fires from `--hud-test` with no click, poll frontmost app (`lsappinfo front` + `osascript System Events`) every ~80ms and the HUD's on-screen state (CGWindowList).

- 4 runs (2 regular, 1 accessory, 1 earlier osascript run). In every run the frontmost app **at the moment the HUD appeared was the same app as just before**, stayed so for the whole ~1 s the HUD was on screen, and **helm-iced was never frontmost** during or after the HUD.
- Caveat: other agents were driving focus at the same time (Chrome, helm-slint, agent-workspace, Tailscale stole focus from TextEdit before the HUD fired in most runs), so the "frontmost app" was not always TextEdit. The claim is "HUD did not change frontmost / did not activate Helm", which held every time. Example: `2.22s front=agent-workspace hud=0 → 2.53s front=agent-workspace hud=1 → 3.65s front=agent-workspace hud=0`.
- No objc2 was needed for this: winit calls `makeKeyAndOrderFront` on the HUD, which doesn't activate an inactive app. Untested: if Helm's settings window *is* key when a HUD fires, the HUD will take key-window status from it inside Helm (would need an NSPanel / `canBecomeKeyWindow = NO` via objc2 to fix).

### Accessory / no Dock icon — PASS

`--accessory` calls `NSApp.setActivationPolicy(.accessory)` through `window::run` after launch (iced/winit gives no API; winit forces `.regular` at launch for unbundled binaries, so it must be set after). `lsappinfo` reports `ApplicationType="UIElement"` (vs `"Foreground"` without the flag). In a bundled .app, `LSUIElement` in Info.plist would do it with zero code (winit respects it when bundled).

### Screenshots

`screencapture` is **blocked** (no Screen Recording permission for the shell: "could not create image from window/display"). Screenshots were taken with Iced's own `window::screenshot` task instead — they show the rendered framebuffer, not OS compositing (no window chrome/shadow; HUD PNG has real alpha corners).

- `screenshots/settings-light.png`, `screenshots/settings-dark.png` (1440×1040 @2x)
- `screenshots/hud-left-third-light.png`, `screenshots/hud-left-third-dark.png` (440×300 @2x, mid-hold)

## Scores (1–5)

1. **HUD non-activating — 4.** Worked with pure Iced API (transparent, borderless, always-on-top, mouse passthrough, positioned) and never activated Helm; loses a point because it's a regular NSWindow that grabs key status within Helm, there's no "non-activating panel"/collection-behaviour API, and the HUD is a fresh wgpu window each time.
2. **Native feel / text rendering — 3.** cosmic-text renders crisply at 2x and the fallback sans looks close to SF, but named system fonts didn't resolve (`"SF Mono"`, `".SF NS Mono"`, `"SF Pro Text"`, `".SF NS"` all silently fell back — Menlo works), glyph fallback is per-run (the mono "LEFT ⅓" HUD label fell back to a non-Menlo face for the whole run), and widgets are custom-drawn, not AppKit (no native focus rings, vibrancy, or text selection behaviours).
3. **Ease of styling the Quiet Tool look — 4.** Every widget takes a `style(|theme, status| Style)` closure with background/border/radius/text colour, so the outlined keycaps, 2pt accent bar, violet toggler and accent-hover buttons were quick; no CSS-like cascade, so every widget gets an explicit closure, and HUD transparency needed a per-window theme trick.
4. **Build time + binary size — 3.** 54.5 s clean release (contended), 2–4 s incremental release, ~1 s incremental dev; 8.5 MB stripped binary and ~95 MB RSS idle (wgpu) are heavy for a menu-bar utility.
5. **Dev ergonomics — 4.** Elm architecture (state → `update` → `view`) is clear, the whole thing compiled first try against the 0.14 API, and `Task`/`Subscription`/`window::*` cover multi-window, timers, theme changes and screenshots; docs lag the 0.14 API (had to read crate source for `daemon`, `ThemeFn`, `Animation`), and anything AppKit-specific (activation policy, panels) means dropping to objc2 via `window::run`.

## Fit for our own shadcn-style copy-in component kit

Good. Components are plain functions returning `Element` (`keycap()`, `outline_button()`, `section_label()` here) parameterised by a `Tokens` struct, so a kit of copy-in `.rs` files (`keycap.rs`, `row.rs`, `toggle.rs`, `hud.rs`) plus a shared `tokens.rs` would drop straight in with no framework registration. Deeper custom widgets use the `advanced` `Widget` trait, which is more verbose but still a single file. Downsides: styling is closure-per-widget (no variants system built in — we'd write our own `Variant` enums), and Iced's breaking-change cadence (0.12 → 0.13 → 0.14 each renamed APIs) means copied components need touch-ups on upgrades.

## Problems hit

- `screencapture` blocked by Screen Recording permission → used in-app `window::screenshot`.
- System font names (SF Mono / SF Pro) didn't resolve in cosmic-text/fontdb; used Menlo for mono and default sans. Bundling a font file (`.font(bytes)`) would be the reliable route.
- `.style()` on the daemon isn't per-window; HUD transparency done via per-window `.theme()` with a transparent palette background.
- No Iced API for activation policy / NSPanel / collection behaviour (e.g. show over fullscreen Spaces) → objc2 required for those.
- Focus test was noisy because sibling agents were switching apps concurrently; result interpreted as "Helm never became frontmost and frontmost didn't change on HUD show".
- `--no-settings --accessory` doesn't apply accessory (hooked to settings-window open) — prototype shortcut.
- Not verified: OS-level transparency/rounded corners as composited on screen (only the framebuffer PNG), mouse passthrough by clicking through, HUD over fullscreen apps.
