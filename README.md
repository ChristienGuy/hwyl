# Hwyl

Hwyl moves and resizes your Mac's windows from the keyboard. Hold Caps Lock, press an arrow, and the window you're using jumps to that side of the screen.

It lives in the menu bar and needs a Mac with Apple silicon (M1 or later) and macOS 15 or later.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/screenshots/settings-granted-dark.png">
  <img src="app/screenshots/settings-granted-light.png" width="600" alt="Hwyl's Settings window: each shortcut with a drawing of what it does">
</picture>

## Install

With [Homebrew](https://brew.sh), in Terminal:

```sh
brew install --cask ChristienGuy/tap/hwyl
```

Use that full name the first time: it tells Homebrew that you trust Hwyl. It asks that of any app outside its own list.

Without Homebrew: download the newest `.dmg` from [Releases](https://github.com/ChristienGuy/hwyl/releases/latest), open it, and drag Hwyl onto Applications.

## First run

Open Hwyl from Applications. Its Settings window asks for two permissions, and shortcuts work once both are on:

| Permission | Why Hwyl needs it |
| --- | --- |
| Accessibility | To move your windows |
| Input Monitoring | To see when you hold Caps Lock and press a key |

Click each **Allow** button, then turn on Hwyl in the list that opens in System Settings. If macOS asks which apps Hwyl may control, choose all of them. If macOS offers to quit and reopen Hwyl, let it. If a permission is on and Hwyl still says it's off, click **Quit & Reopen**, or quit Hwyl from its menu bar icon and open it again.

Hwyl doesn't save or send what you type.

To have Hwyl start with your Mac, open Settings, click the sliders button at the top right, and turn on **Launch at login**.

## Shortcuts

| Keys | Name | What it does |
| --- | --- | --- |
| Caps Lock + ← | Left half | Fills the left half. Press again for a third, then two thirds |
| Caps Lock + → | Right half | The same, on the right |
| Caps Lock + Space | Maximise | Fills the screen |
| Caps Lock + ↓ | Centre | Centres the window and keeps its size |
| Caps Lock + ↑ | Restore | Puts the window back where it was before Hwyl moved it |
| Caps Lock + [ | Previous display | Moves the window to the display on the left |
| Caps Lock + ] | Next display | Moves the window to the display on the right |

While Hwyl runs, Caps Lock no longer types in capitals: it's a key to hold, which Hwyl calls Hyper (✦). To have it back for a while, choose **Pause Hwyl** from the menu bar icon. Quitting Hwyl gives it back too.

With any key Hwyl doesn't use, holding Caps Lock is the same as holding ⌃⌥⇧⌘, so you can set up shortcuts for it in other apps.

## Change the keys

Choose **Settings…** from the menu bar icon and click a shortcut's keys. Then:

- hold Caps Lock and press the new key, or
- press Delete to leave it without one, or
- press Escape to keep it as it was.

If another shortcut had that key, it loses it; **Undo** puts both back. **Reset** brings back the original key.

## Settings file

You don't need this file, but you can edit it or keep it with your dotfiles. It's `~/.config/hwyl/config.toml`, and Hwyl picks up changes when you save. If it doesn't exist, create it. With the standard values it looks like this:

```toml
# Space around windows, from 0 to 100
gap = 0

# Look for a new version about once a day
check-for-updates = true

# Install it too, while you're not using your Mac
update-automatically = false

# The key to press with Caps Lock, or "none"
[bindings]
snap-left = "left"
snap-right = "right"
maximise = "space"
centre = "down"
restore = "up"
prev-display = "["
next-display = "]"
```

Leave out anything you don't want to change. If the file has a mistake in it, Hwyl keeps the settings it had until it's next opened. From then on it uses the standard ones, until you fix the file, and doesn't check for updates or install them.

## Update

Hwyl checks for a new version about once a day. When there is one, click **Update** at the top of Settings, or **Update Hwyl** in the menu bar icon's menu. Hwyl installs it and opens again. Your settings and permissions stay.

To have that happen by itself while you're not using your Mac, click the sliders button in Settings and turn on **Update automatically**. Where replacing Hwyl takes an administrator's password, it still waits for you to click **Update**. If you turn it off again, a version that's already downloaded still goes in when Hwyl next quits.

If an update fails, try again, or get it another way. With Homebrew, use the full name, so that it looks for the newest version:

```sh
brew upgrade --cask ChristienGuy/tap/hwyl
```

This quits Hwyl, updates it and opens it again. If macOS asks whether Terminal may control Hwyl, allow it: that's how Homebrew quits it.

Without Homebrew: quit Hwyl from its menu bar icon, then install the new `.dmg` from [Releases](https://github.com/ChristienGuy/hwyl/releases/latest) over the old copy.

## Uninstall

With Homebrew, this removes Hwyl and moves its settings to the Trash. Leave out `--zap` to keep the settings.

```sh
brew uninstall --zap --cask hwyl
```

If your settings file is a link to one kept elsewhere, only the link goes.

Without Homebrew: turn off **Launch at login** behind the sliders button in Settings, quit Hwyl from its menu bar icon, and drag it from Applications to the Trash. To remove its settings too, choose Go > Go to Folder in Finder for each of these, and drag it to the Trash. Some may not be there:

- `~/.config/hwyl`
- `~/Library/Application Support/me.chrisguy.hwyl`
- `~/Library/Caches/me.chrisguy.hwyl`
- `~/Library/Preferences/me.chrisguy.hwyl.plist`
- the ones in `~/Library/HTTPStorages` that start with `me.chrisguy.hwyl`

macOS keeps the permissions either way. To remove them, open System Settings > Privacy & Security, and in both Accessibility and Input Monitoring select Hwyl and click −.

## Caps Lock doesn't work

Quitting Hwyl gives Caps Lock back. If Hwyl was forced to quit, that can't happen, and Caps Lock may do nothing. Open Hwyl and quit it from its menu bar icon, or run this in Terminal:

```sh
/Applications/Hwyl.app/Contents/MacOS/hwyl --restore-caps
```

If you've already deleted Hwyl, restart your Mac.

## Privacy

Hwyl is open source, so you can check what it does.

About once a day, Hwyl asks GitHub what the latest version is, and it downloads updates from there. These requests hold nothing that identifies you or your Mac, though GitHub sees your internet address, as any website does. To stop them, click the sliders button in Settings and turn off **Check for updates**; a download that has begun still finishes, and goes in when Hwyl next quits. Hwyl sends nothing else.

## Report a problem

[Open an issue](https://github.com/ChristienGuy/hwyl/issues/new) and say what you pressed, what happened and what you expected. Add your macOS version and Hwyl's, which is behind the sliders button in Settings.

Found a security problem? [Report it privately](SECURITY.md) instead.

## Licence

The code is under the [MIT licence](LICENSE). The name Hwyl and its paper boat icon aren't: if you share your own version, give it another name and icon.

To build Hwyl or change it, see [CONTRIBUTING.md](CONTRIBUTING.md).
