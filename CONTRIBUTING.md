# Contributing

Thanks for having a look. It's just me working on this in my spare time, so I might be slow to reply, and I'll sometimes say no to things that are perfectly good.

Small fixes are the easiest to say yes to. For anything bigger, please open an issue first so you don't spend a weekend on something I can't take.

## Running it

You need an Apple silicon Mac, Xcode's command line tools (`xcode-select --install`), stable Rust and [`just`](https://github.com/casey/just). You don't need an Apple developer account.

```sh
just cert    # once, makes a signing certificate for your Mac
just run     # build it and open it
just test
just lint
```

Quit your normal copy of Hwyl first, or the two of them will fight over Caps Lock. If a crash leaves Caps Lock stuck, run `just restore-caps`.

`just --list` shows everything else. `just storybook` is a good one, it opens all the UI components on their own.

## Before you open a PR

Run `just test` and `just lint`. GitHub runs them too. Linting needs a few more tools: `brew install cargo-shear shellcheck actionlint`.

If you've changed how something looks, read [DESIGN.md](DESIGN.md) first. It has the reasons things look the way they do, and the ideas that didn't make it. Then run `just settings-check` and `just stories-check` to compare your changes with the saved screenshots. GitHub doesn't run those two.

[AGENTS.md](AGENTS.md) has a few more rules. They're for people as well.

You'll see `HELM-` numbers in the commits. Hwyl used to be called Helm, and those are from my own issue tracker, so you can ignore them.

Anything you send is under the same [MIT licence](LICENSE) as the rest.

## More detail

- [docs/development.md](docs/development.md) covers signing, icons, the config file and how updates work.
- [docs/releasing.md](docs/releasing.md) is how I put out a release.
