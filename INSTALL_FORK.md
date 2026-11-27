# herdr-app — hurt fork

A fork of [herdrdev/herdr-app](https://github.com/herdrdev/herdr-app), on top of upstream
`master` at `1180a5c`.

Branches:

- `hurt` (default) is upstream plus our changes. This is the one you want.
- `master` holds only upstream's commits, so syncing stays a fast-forward. It is not always
  current: compare it with upstream before relying on it.

## What's different from upstream

`git diff --stat master..hurt` lists all of it.

**Text thickness on macOS.** A `font_thicken_strength` setting (0–255) sets the stroke weight of
every glyph, the way Ghostty's `font-thicken-strength` does. The Settings window has a stepper for
it and an Auto button that removes the key. Without it upstream thickens light and colored text by
its brightness and offers no control besides turning font smoothing off for the whole app.

**No usage data, no feedback upload.** The daily usage report and the feedback form never send,
whatever the build or the environment (`src/telemetry.rs`, `src/feedback.rs`). Upstream already
keeps builds from source silent; the fork makes it unconditional. Set `"telemetry": false` in
`settings.json` as well, so nothing is collected locally either.

## Build and install (macOS)

```sh
git checkout hurt
just install
```

`just install` builds the app into `~/Applications/Herdr.app`. To sign it with your own Developer
ID instead of an ad-hoc signature, re-sign and then **put a fresh copy of the bundle in place**:

```sh
codesign --force --options runtime --timestamp \
  --entitlements scripts/macos-entitlements.plist \
  --sign "Developer ID Application: <you>" ~/Applications/Herdr.app
ditto ~/Applications/Herdr.app /tmp/Herdr-fresh.app
mv ~/Applications/Herdr.app /tmp/Herdr-old.app
mv /tmp/Herdr-fresh.app ~/Applications/Herdr.app
```

Re-signing a bundle that has already been launched leaves the kernel holding its old signature:
the next launch is killed with `Code Signature Invalid` although `codesign --verify` says the
bundle is valid on disk. A fresh copy has no such history.

## Following upstream

```sh
git fetch upstream
git checkout master && git merge --ff-only upstream/master && git push origin master
git checkout hurt && git branch hurt-pre-$(date +%y%m%d) && git rebase master
git push origin hurt-pre-$(date +%y%m%d)
git push --force-with-lease origin hurt
```

The pre-rebase branch is pushed first, so the history before the rebase exists somewhere besides
one machine. Then build and install as above.
