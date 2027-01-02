# Hwyl

- Changing anything people see: read `DESIGN.md` first.
- Adding, changing or documenting a component in `crates/kit`: follow `crates/kit/AGENTS.md`.
- Changing keys, settings, permissions or anything else users do: update the user guide, `README.md`.
- Building a view in `app/`: use the kit's components (`just storybook` shows them). Components of its own fail the tests.
- Changing the settings window or onboarding: run `just settings-check`. Look at each new picture before `just settings-accept`.
- Commands are in `justfile`, building in `CONTRIBUTING.md`, signing, icons, config and updates in `docs/development.md`, releases in `docs/releasing.md`.
- `README.md`, `CONTRIBUTING.md` and `SECURITY.md` are in the maintainer's voice: first person, casual, full sentences. Leave rare cases out of them; they go in `docs/`.

## Rust

- `cargo test --workspace` runs every Rust test: none behind a feature. A fake that the pictures need too is `#[cfg(any(test, feature = "snapshot"))]`.
- `pub` in a library crate means another crate uses it. Apple's types stay inside `platform`.
- Modules of the app need each other one way. `app/tests/structure.rs` lists the exceptions.
- A comment says what the code can't: why, a contract, a unit, a limit. First try a better name or type. Delete it if it only restates the code. Name no issues.
- Two fields that must agree are one field, or an enum.
- Outside tests: `expect("why it can't fail")`, never `unwrap`. A lint that is wrong here: `#[expect(lint, reason = "…")]`.
- Errors: an enum in `platform`, `anyhow` in `app`. Add a variant only if someone matches on it.
- A test checks behaviour. It never restates a constant or a table.
- Removing a feature: also remove what only it used, in every crate and `Cargo.toml`.
