# Hwyl

I wanted a Hyper key and window management in one app, with my own UI. So I built it.

Hwyl is a little Mac menu bar app that turns Caps Lock into Hyper (⌃⌥⇧⌘) and uses it to move your windows around. Hold Caps Lock, press ←, and your window takes up the left half of the screen.

The name is Welsh for fun. It also means a ship's sail, hence the paper boat.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/screenshots/settings-granted-dark.png">
  <img src="app/screenshots/settings-granted-light.png" width="480" alt="Hwyl's Settings window, listing each shortcut with a drawing of what it does">
</picture>

## What's Hyper?

It used to be a real key. The [space-cadet keyboard](https://en.wikipedia.org/wiki/Space-cadet_keyboard) had one in 1978, along with Control, Meta and Super, because apparently one or two modifiers wasn't enough. The ✦ you'll see in Hwyl's Settings is its symbol.

Macs don't have one, and most people get on fine without it. But if a single key can press ⌃⌥⇧⌘ for you, you get a load of extra shortcuts that other apps rarely use.

That's what Hwyl does with Caps Lock. It keeps a few keys for moving windows, and everything else goes through to your other apps as ⌃⌥⇧⌘ plus the key. Set Hyper + T to open your terminal, or whatever you like.

## Getting it

You'll need an Apple silicon Mac on macOS 15 or later.

```sh
brew install --cask ChristienGuy/tap/hwyl
```

If you don't use Homebrew, grab the `.dmg` from the [Releases page](https://github.com/ChristienGuy/hwyl/releases/latest).

It'll ask for two permissions the first time you open it. They sound a bit scary, so here's what they're for. Accessibility lets Hwyl move other apps' windows. Input Monitoring lets it see that you're holding Caps Lock and which key you press with it. It doesn't save what you type or send it anywhere, and the code's all here if you want to check.

Once they're on, it gets you to try the shortcuts on its own window, so you can see what they do. It only does that once, and you can skip it.

If you've turned both on and Hwyl still says one is off, quit it and open it again.

Also check that no other app is remapping Caps Lock. If one is, turn that off first or they'll fight over it.

## The keys

| Keys | Name | What it does |
| --- | --- | --- |
| Caps Lock + ← | Left half | Press again for a third, then two thirds |
| Caps Lock + → | Right half | Same, on the right |
| Caps Lock + Space | Maximise | Fills the screen |
| Caps Lock + ↓ | Centre | Keeps the window's size |
| Caps Lock + ↑ | Restore | Puts it back where it was before Hwyl moved it |
| Caps Lock + [ | Previous display | Moves it to the display on the left |
| Caps Lock + ] | Next display | Moves it to the display on the right |

Don't like one? Click it in Settings, then hold Caps Lock and press the key you'd rather have.

You do lose normal Caps Lock while Hwyl is running. If you need to shout for a bit, pick Pause Hwyl from the menu bar.

## The config file

Your settings live in `~/.config/hwyl/config.toml`, so you can keep them with your dotfiles. It's also the only place to add a gap around your windows. Hwyl picks up changes when you save. These are the defaults:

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

## Updates

Hwyl checks GitHub once a day and shows an Update button in Settings when there's a new version. You can have it install updates by itself, or turn the check off completely. That check, and downloading the update, is the only time Hwyl goes online.

You can also run `brew upgrade --cask ChristienGuy/tap/hwyl`.

## Caps Lock is stuck

Hwyl gives Caps Lock back when it quits. If it gets force quit it can't, and the key might do nothing at all. Open Hwyl and quit it normally, or run this:

```sh
/Applications/Hwyl.app/Contents/MacOS/hwyl --restore-caps
```

Already deleted it? Restart your Mac and you're sorted.

## Uninstalling

```sh
brew uninstall --zap --cask hwyl
```

`--zap` puts your settings in the Trash too, so leave it off if you might come back. If you used the `.dmg`, turn off Launch at login, quit Hwyl, then bin it.

## Something broken?

[Open an issue](https://github.com/ChristienGuy/hwyl/issues/new) and tell me what you pressed and what happened, plus your macOS and Hwyl versions. If it's a security problem, please [tell me privately](SECURITY.md) instead.

If you want to fix it yourself, even better. Start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Inspiration and alternatives

Hwyl was inspired by these two, both by Ryan Hanson. They're great apps, and well worth a look if Hwyl isn't quite what you're after.

- [Hyperkey](https://hyperkey.app/) turns Caps Lock, or any modifier key, into Hyper.
- [Rectangle](https://rectangleapp.com) moves and resizes windows with keyboard shortcuts, or by dragging them to the edge of the screen.

## Licence

The code is [MIT](LICENSE), so do what you like with it. The name and the boat aren't included. If you put out your own version, please give it its own.
