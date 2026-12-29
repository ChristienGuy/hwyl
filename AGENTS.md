# Hwyl

- Changing anything people see: read `DESIGN.md` first.
- Adding, changing or documenting a component in `crates/kit`: follow `crates/kit/AGENTS.md`.
- Changing keys, settings, permissions or anything else users do: update the user guide, `README.md`.
- Building a view in `app/`: use the kit's components (`just storybook` shows them). Components of its own fail the tests.
- Changing the settings window or onboarding: run `just settings-check`. Look at each new picture before `just settings-accept`.
- Commands are in `justfile`, building in `CONTRIBUTING.md`, signing, icons, config and updates in `docs/development.md`, releases in `docs/releasing.md`.
- `README.md`, `CONTRIBUTING.md` and `SECURITY.md` are in the maintainer's voice: first person, casual, full sentences. Leave rare cases out of them; they go in `docs/`.
