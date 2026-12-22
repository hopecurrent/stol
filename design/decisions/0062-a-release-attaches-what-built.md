# 0062 — A release attaches what built, and names the platform that is missing

Date: 2026-12-22. Decided by the writer, for the owner to change. Adds to
0049 and 0054.

## Context

`v0.1.0-rc.4` was tagged at `25c89cc` and its notes merged, but the
release held no assets. `.github/workflows/release.yml` built four
platforms in one matrix with `strategy: fail-fast: true`, and the job
that attaches, `release`, was `needs: build`: it waited on every
platform. `aarch64-apple-darwin`'s runner was not available that day, so
its build sat queued and was cancelled having run no step — and the
three platforms that did build, `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-musl` and `x86_64-pc-windows-msvc`, withheld
every asset with it. A dependant that pins the release, thread-flow
among them, could not move its pin.

## Decision

1. **One platform's build does not cancel the others.** The matrix runs
   with `fail-fast: false`.
2. **The job that attaches does not wait on a platform that did not
   build.** It runs once the builds are done, whatever their answers
   (`if: !cancelled()`), and attaches every asset that did build with
   one `SHA256SUMS` over them.
3. **A release says plainly which platform is missing, and why.** The
   body names each asset that is not there and the ending of its build
   job — a runner not available in time, a failed build, a build that
   did not finish. A release with a silent gap is the fault this
   repository's own checks exist to prevent.
4. **The darwin target stays in the matrix.** The gap is filled when
   the platform builds again, not by dropping it.

## Chosen by the writer

The owner may change any of these.

- The missing platform is named in a blockquote at the top of the
  release body, above the notes, so it is read first.
- The reason is read from the build job's `conclusion` in the run, in
  one plain phrase.
- `SHA256SUMS` is written over the assets that are there, so a
  dependant that fetches one still checks it.
