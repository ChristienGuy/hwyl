# Config file

Settings in a TOML file, picked up when it's saved.

## Sub-features

- `launch`: read when Hwyl opens.
- `reload`: read again on save.
- `mistake`: a broken file keeps the settings Hwyl had.

## How to get to it (user POV)

- Edit `~/.config/hwyl/config.toml`.

## Driving it with verify.sh

- **At launch.** The gap recipe in [move-windows.md](move-windows.md): the window lands inside the gap.
- **Reload.** `$V open config1 settings`, then `$V config config1 'gap = 10'`. Prints `config reloaded` with `gap: 10.0`.
- **Mistake.** `$V config config1 'gap = "wide"'`. Prints an error ending `keeping the last good config`.
- **Close.** `$V stop config1`.

## Gotchas

- Saving the settings Hwyl already has logs nothing, and the command fails.
- Reload is proven by the log only. No window is moved with the new gap.
