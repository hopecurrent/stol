# 0055 — With an image, the start asks only that a leaf file is there

Date: 2026-12-17. Decided by the writer, on the owner's word that the work is approved; to be
confirmed by the owner. Adds to decision 0029, point 2, and to decision 0054.

## Context

A stol's start, and `stol check --host`, refuse a weave whose command cannot be run
(`STOL-command`): a leaf file in the `leaves/` folder beside the weave that is not there, is not
a file, or cannot be run. Until now "cannot be run" asked this machine: on Unix, whether the
file has an execute bit; on Windows, whether `sh` is on the `PATH` when the file's name does not
end as Windows runs (decision 0054, point 5).

With an `image` in the threading, no command of the weave runs on this machine: each runs in a
new container of the image (decision 0029, points 1 and 2), and the image holds the leaf file at
`leaves/<name>` in its working directory. So the start asked a question of a machine that would
not run the file. On Windows a stol with an `image` on a machine with no `sh` refused to start,
though its commands would run in the image's `sh` (finding 163). Decision 0029, point 2 says a
command that runs on one place and not another, because of what was found on the machine, is a
fault: the same weave must not pass or fail its start by what this machine has.

## Decision

1. **With an `image`, the start asks only that a leaf file is there**, on every system: a leaf
   file that is not in the folder the image is built from, or is not a file, refuses the start;
   whether this machine could run it is not asked.
2. **A list whose first item is a path is not looked for on the host** when the weave has an
   `image`: the path names a file in the image, which this machine cannot look at.
3. **With no `image`, nothing changes**: the start asks what it asked before, on each system.
4. **`stol check --host` asks the same** as the start, by the same function
   (`command::unfound`, with whether the weave runs inside its image).

## Consequences

- **On Unix, a leaf with no execute bit is no longer refused at the start when the weave has an
  `image`.** `docker build` keeps the modes of the files in the build folder, so an image built
  with a plain `COPY` of such a leaf holds it with no execute bit. Such a weave used to be refused
  when the stol started; now it starts, and the command fails when it runs, with exit status
  126 from the image's `sh` or `docker run`. The example `examples/issues/Dockerfile` copies its
  leaf with `COPY --chmod=755`, and is not affected.
- What decides whether an image's leaf can be run is the image's build, where it is set, not
  the folder on the host.
- The start no longer differs by system for a weave with an `image`.

## What the owner has not confirmed

- That a weave with an `image` and a leaf with no execute bit now starts, and fails at the
  command (exit 126), rather than being refused at the start.
- That a list's first item, given as a path, is not checked at all when the weave has an
  `image`.
