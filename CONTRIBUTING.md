# Contributing

Thanks for wanting to help.

- **Questions and ideas:** [Discussions](https://github.com/arugula-salad/arugula/discussions).
- **Bugs:** open an issue with the bug template. Say what you ran, what you
  expected and what happened, plus `arugula --version` and your OS.
- **Security problems:** see [SECURITY.md](SECURITY.md). Please don't
  file those as issues.
- **Where else to get help:** [SUPPORT.md](SUPPORT.md).

Everyone here keeps to the [code of conduct](CODE_OF_CONDUCT.md).

## Changes

[docs/development.md](docs/development.md) covers building and the code's
layout, and [docs/testing.md](docs/testing.md) the tests. In short:

```sh
just bootstrap   # once: toolchains and the web client's packages
just check       # what CI runs: format, lints, the Rust tests and interop
just e2e         # the browser tests (run them if you touched web/)
```

- Open an issue first for anything bigger than a small fix, so we can agree
  on the shape before you spend time on it.
- Adding a block type (a pane that isn't a terminal, like a PR or a Doc)?
  [docs/block-types.md](docs/block-types.md) walks through it, with a
  checklist of every file to touch and the tests to run.
- Keep a pull request to one change, with tests where it changes behaviour,
  and docs updated if they'd become wrong.
- CI doesn't run on pull requests: it runs on our own machines, on every
  push to `main`. Run `just check` (and `just e2e` if you touched web/)
  before you open one; a maintainer runs them again before merging.

Control and the platform are closed source and not in this repository
(README, "What's open"). The web client's control-mode pages are tested
against control in its own repository after a change here lands, so a pull
request that breaks them is fixed in a follow-up.

By contributing you agree your work is licensed under the project's terms:
MIT OR Apache-2.0, at the user's option.
