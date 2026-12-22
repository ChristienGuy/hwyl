# Helm UI prototype — GPUI + gpui-kit

Throwaway comparison prototype: settings window + non-activating HUD, fake data.

## Run

```sh
cargo run --release                       # accessory app (no Dock icon), follows system appearance
cargo run --release -- --mode=dark        # force light|dark at launch (also a toggle in the header)
cargo run --release -- --hud-test         # fire a "LEFT ⅓" HUD 3s after launch (focus test)
cargo run --release -- --hud-hold=2500    # longer HUD hold, for eyeballing
cargo run --release -- --dock             # stay a Regular app (Dock icon)

# in-process screenshots (no Screen Recording permission needed):
cargo run --release --features snapshot -- --snapshot=$PWD/screenshots
```

## Versions

| crate | version |
|---|---|
| `gpui` (standalone, zed-industries/gpui) | 0.3.0 (crates.io) |
| `gpui-kit` (longbridge, re-exports gpui + gpui-base + gpui-component) | 1.1.0 (crates.io) |
| `gpui-component` | 1.1.0 (pins `gpui = "=0.3.0"`) |
| `objc2` / `objc2-app-kit` | 0.6.5 / 0.3.2 |
| rustc | 1.100.1, Apple M4 Pro, 12 cores |

Crates.io versions built first try; no git pin needed. One dependency (`gpui-kit = "1.1.0"`).

## Scores

| | score | note |
|---|---|---|
| HUD non-activating | **5** | `WindowKind::PopUp` + `focus: false` → `NSPanel` with `NonactivatingPanel` at popup level (101), all Spaces; focus test showed no frontmost change. |
| Native feel / text | **4** | Crisp CoreText text, real Menlo for mono, system font for body; but it's a custom-drawn GPU UI, not AppKit controls (no native focus rings, no vibrancy unless `Blurred`). |
| Styling the Quiet Tool look | **5** | Tailwind-ish Rust builder (`.h(px(36.)).border_l_2().font_family(MONO)`) made every spec detail easy; gpui-component theming needed one trick (see problems). |
| Build time + size | **3** | Clean release 100 s (1m40s, other builds running in parallel), incremental 1.9 s, stripped binary 13.3 MB, ~508 crates in the tree. |
| Dev ergonomics | **4** | Good docs in source, hot path fast; but API churn is real (0.3 `open_window` is async/`Task`), and screenshots/tests need the `test-support` feature. |

## Numbers

- Clean `cargo build --release`: **100.4 s** wall (589 s CPU) — separate target dir, sibling agents building concurrently, so treat as an upper bound.
- Incremental (`touch src/main.rs`): **1.9 s**.
- Release binary (`strip = true`): **13.3 MB** (13,299,872 B).
- Idle memory, settings window open: **RSS ≈ 98 MB** (100,768 KB), `phys_footprint` **44 MB**.

## HUD / focus

- Built entirely with GPUI options: `kind: WindowKind::PopUp`, `focus: false`, `window_background: Transparent`, `display_id: primary`, bounds = bottom-middle of the display. Fade in 120 ms / hold 700 ms / fade out 200 ms via a 16 ms timer loop driving `opacity`, then `window.remove_window()`.
- **objc2 lines needed: 1 call (≈10 lines incl. handle plumbing, 1 `unsafe`)** in `src/native.rs` — `setIgnoresMouseEvents(true)` for click-through, because GPUI 0.3 has no passthrough option. Everything else is GPUI API.
- **Focus test** (`--hud-test --hud-hold=2500`, frontmost sampled every ~100 ms with `lsappinfo front` + HUD presence via `CGWindowListCopyWindowInfo` layer 101):
  ```
  0.01 front=TextEdit       hud_windows=0
  0.52 front=agent-workspace hud_windows=0   # host app re-activated itself, before the HUD
  2.25 front=agent-workspace hud_windows=1   # HUD shown
  5.35 front=agent-workspace hud_windows=0   # HUD removed
  osascript System Events frontmost after: agent-workspace
  ```
  Second run: `agent-workspace` frontmost from 0.02 s, HUD visible 1.76–4.78 s, frontmost never changed. **Helm (`helm-gpui-proto`) never became frontmost while the HUD was up.** Caveat: the agent's host app grabbed focus back from TextEdit before the HUD fired, so the "other app" was the host, not TextEdit. Click-through was set but not tested by clicking.

## Accessory / no Dock

Works with GPUI's own API, no objc2: `cx.set_activation_policy(ActivationPolicy::Accessory)` right after launch (0.3 added this explicitly "for an accessory app that shows windows, such as a menu bar utility"). `lsappinfo` reports `type="UIElement"`; settings window still opens and `cx.activate(true)` brings it front. The older "Accessory only when headless" note is out of date for 0.3.0. No status-item (menu bar icon) API was tried.

## Screenshots

In `screenshots/`: `settings-light.png`, `settings-dark.png`, `hud-left-third-light.png`, `hud-left-third-dark.png`, `hud-next-display-dark.png` (HUD captured ~700 ms in, mid-hold).

`screencapture` is **blocked** here ("could not create image from display/window" — no Screen Recording permission for the agent), so these come from GPUI's offscreen `Window::render_to_image` (same Metal scene, not composited on the desktop; HUD corners show the panel colour rather than the desktop behind).

## Fit for our own shadcn-style copy-in kit

Strong. gpui-kit's own architecture is the shadcn split: `gpui-base` (unstyled behaviour/state/a11y, like Base UI) under `gpui-component` (styled layer). A Helm kit could depend on `gpui-base` only and copy-in our own styled components (keycap, row, section label, segmented control are already ~20-line functions here). The styling DSL is plain Rust builder methods, so copy-in components are just `.rs` files — no macro DSL or separate markup language to fight.

## Problems hit

- `Theme::update` setting `primary` didn't recolour buttons: buttons read semantic tokens (`button_primary*`), so those had to be set too; Switch thumb went black in dark until `switch_thumb` set.
- gpui-component ghost buttons' `toggled` state is barely visible; replaced the light/dark control with a hand-rolled segmented control (5 minutes).
- `FluentBuilder` (`.when`) needs `use gpui_kit::prelude::FluentBuilder`; `Window::window_handle` is ambiguous with `HasWindowHandle`, needs UFCS.
- Content didn't fit 720×520 at 36 pt rows + 28–36 pt margins; window is 720×560 with permissions and HUD previews side-by-side.
- No public screenshot API without `test-support`; agent couldn't use `screencapture`.
- 508-crate tree (gpui-kit pulls the `gpui-fast` backend into the lockfile even unused) — slowish clean build.
