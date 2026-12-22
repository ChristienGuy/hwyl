# UI library prototypes (HELM-2)

Throwaway. Same spec per lib: settings page + non-activating HUD, fake data. Details and run instructions in each `prototypes/<lib>/README.md`.

Screenshots are in-app renders (`--snapshot`): `screencapture` was blocked (no Screen Recording permission), so no window chrome or desktop compositing is shown.

## Scores (1–5)

| | GPUI 0.3 + gpui-kit 1.1 | Slint 1.19 | Iced 0.14 | Tauri 2.13 (control) |
| --- | --- | --- | --- | --- |
| 1. HUD non-activating | 5: real NSPanel (`WindowKind::PopUp`) | 5: plain window, never activated | 4: plain window; may steal key from own settings window | 4: NSPanel via `tauri-nspanel` |
| 2. Native feel / text | 4: system font + real Menlo | 3: SF Mono fell back, used Menlo; ✦ broke in SF fallback | 3: SF fonts wouldn't load by name | 3: crisp WebKit text, web feel |
| 3. Styling Quiet Tool | 5 | 5 | 4 | 5 |
| 4. Build / size | 3 | 3 | 3 | 3 |
| 5. Ergonomics | 4: 0.x churn, thin docs | 4: `.slint` DSL, winit hooks need unstable feature | 4: docs lag 0.14 | 4: two languages, rebuild per asset change |
| objc2 lines | ~10 (click-through) | 0 | 4 (accessory policy) | 0 |
| Accessory (no Dock) | native API | native (winit builder) | objc2 | native |
| Own copy-in kit fit | strong: `gpui-base` (unstyled) under styled layer, shadcn-like | good: `.slint` kit files | good: plain fns + tokens | web kit only (TS/CSS) |

## Numbers

Clean builds ran with all four building concurrently; treat as upper bounds.

| | GPUI | Slint | Iced | Tauri |
| --- | --- | --- | --- | --- |
| Clean release | 100s | 76s | 54s | 99s |
| Incremental release | 1.9s | 5.0s | 2.1–4.2s | 13.5s |
| Binary (stripped) | 13.3 MB | 14.1 MB | 8.5 MB | 6.6 MB |
| Idle memory | 98 MB RSS / 44 MB footprint | ~110 MB RSS | ~95 MB RSS | 232 MB RSS summed / 81 MB footprint |
| Crates | ~508 | ~356 | — | 232 |

## Focus tests

All four: Helm never became frontmost while HUD showed. Desktop was noisy (sibling agents switching apps), so "frontmost app unchanged" holds only as "Helm never frontmost". Untested everywhere: HUD firing while Helm's own settings window is key, and real click-through.
