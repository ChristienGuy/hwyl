# Onboarding

The first launch asks for two permissions, then has people try the shortcuts on its own window.

## Sub-features

- `open`: the window opens.
- `steps`: granting permissions, trying shortcuts, skipping.

## How to get to it (user POV)

- Open Hwyl for the first time with a permission missing.

## Driving it with verify.sh

- **Open.** `$V open onboarding1 onboarding`. One window is listed.
- **Close.** `$V stop onboarding1`.

## Gotchas

- This opens it with `--onboarding`. Whether a first launch shows it is covered by the tests in `app/src/setup.rs`.
- The steps need real key presses: by hand. How each looks: `just settings-check`.
- Don't press its permission buttons: they ask macOS for real.
