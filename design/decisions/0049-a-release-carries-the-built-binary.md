# 0049 — A release carries the built binary

Date: 2026-12-14. Decided by the owner. Supersedes, in part, decision
0040 (its proposal that a candidate is "a tag and notes only, with
nothing built or published") and the owner's earlier answer that
`design/release.md` holds, "Tag and notes only". Adds to decision 0040.

## The owner's words

- "if possibly pin a stol release for everyone to use"

## Context

Until this decision nothing built `stol` for anyone else. Each
repository that runs a weave, the design loop's and thread-flow among
them, checked stol out at a commit and built it from source in its own
pipeline, minutes of every run, and each could pin a different commit.
The org spec's `git-install-from-build-artifact` asks that an install is
a copy of a build, never a checkout.

## Decision

1. **A release tag carries the `stol` binary, built in stol's own
   pipeline**, attached to the tag's GitHub release with one `SHA256SUMS`
   file over every asset. A dependant fetches the asset for its platform
   by the tag, checks it, and builds nothing.

## Chosen by the writer

The owner may change any of these.

- **The platforms**: Linux on x86_64 and on arm64, and macOS on arm64.
  Linux arm64 is there because a container on an arm64 Mac is arm64 and
  is not emulated. macOS on x86_64 and Windows are not built.
- **Linux is built for musl**, libc linked in, as the root `Dockerfile`
  builds it: one file that runs in any image of its architecture.
- **The names**: `stol-<tag>-<target>.tar.gz`, the target as Rust writes
  it (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`,
  `aarch64-apple-darwin`), each holding one file, `stol`.
- **`.github/workflows/release.yml`** builds on a pushed tag `v*`, or by
  hand for a tag that exists, and makes the tag's release from
  `design/releases/<tag>.md` when there is none, a pre-release when the
  tag has `-rc`. Only the job that attaches may write, with the default
  token and no other secret.
- **`stol --version`** says the build (`STOL-version`): the workspace's
  version and the commit the tag names, which the build is told in
  `STOL_COMMIT`. `Cargo.toml` still says `0.1.0` for a candidate, so the
  commit is what tells two candidates apart.
- **Not signed, and no list of what a build contains.** The org spec's
  `git-code-signed-release` and `git-sbom` now have something to bind and
  are not met. `SHA256SUMS` on the release shows a download is whole; a
  dependant that pins the asset's SHA-256 in its own repository is also
  told when an asset was replaced.
- **No image is published.** The root `Dockerfile` still builds from
  source.
