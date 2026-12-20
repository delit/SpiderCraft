# Contributing to SpiderCraft

Thank you for helping. SpiderCraft is a small project in early alpha, so it is a good idea to open an
issue before you start on something large. That way we can agree on the approach first.

## Reporting a bug

Open an issue and include:

- the SpiderCraft version (`spidercraft-cli --version`) and
  your Windows version;
- what you did, what you expected and what happened instead;
- if you can, an address or a small page that shows the problem. Please don't share private sites.

## Making a change

1. Fork the repository and make a branch for your change.
2. Build and test:

   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

   The window tests draw the app off-screen. If they crash on your computer, run them one at a time
   with `cargo test -p spidercraft-desktop --test window -- --test-threads=1`.
3. If you add a check, add its explanation in both `crates/rules/texts/en.json` and
   `crates/rules/texts/sv.json`, and a page with the fault in `testsite`.
4. Note user-visible changes in `CHANGELOG.md`.
5. Open a pull request that says what it changes and why. CI must pass.

## Clean room

SpiderCraft is written from scratch. Do not copy code, text, icons or layouts from other crawlers or
from their documentation, even with small changes. Describe how something should work in your own
words, and build it from that.

## Licence

By contributing, you agree that your contribution is licensed under MIT OR Apache-2.0, the same as
the rest of SpiderCraft.
