# 0053 — A host started again ends the commands that were running

Date: 2026-12-14. Decided by the writer, on the owner's word that the work
is approved. Settles the first point of "Not decided here" in decision
0038, and adds to rule R9 (`roadmap/stol.md`).

## Context

A command still running when its host stops is not run again when the host
starts (R9). Nothing said how it ended either. The record kept the
command's number, so it stayed in its state for as long as the weave wrote
no `after`, and every `PATCH` of it was refused, 409, "the command is
running", when no command was. Run 2026-12-14 with the real binary: a
record whose stol was killed while its command ran, and started again,
was in the command's state until it was deleted.

Decision 0038 gives each command a deadline that `step` keeps, which would
end it later. That is plan item 28.10, and it is not built. A host that
starts knows more than a deadline does: no command it finds in its store
is one it is waiting for.

## Decision

1. **A host started over a store ends every command a record there still
   holds, as failed, at once.** The reason said is "the host stopped while
   it ran". The record takes the way out the weave wrote after a failure;
   with none open it is let go, as after any failure (`STOL-gone`).
2. **A command is still never run again.** What it did before the host
   stopped is not known. A weave that wants another try writes a way back.
3. **It is said the way an ending the store could not keep is said**: the
   host owes it, asks to be woken at once, and says it again a second on
   until the store keeps it. No second path is added.
4. **The weave that counts is the one the host is started with.** A record
   in a state that has no command in that weave is left as it is: there is
   no ending to show it.

## Consequences

- `STOL-restart` in `specs/stol.md`. Finding 136 is settled: an ending
  owed and forgotten is said, as failed, by the next host.
- 28.10 stays. What is left to it is a place that goes on running and
  never says how a command ended.
- `stol.command.ended` of such a command says as its duration the time
  from the command's start to this ending, the time the host was stopped
  included.
- A host killed outright cannot kill its commands, so one may still be
  running when the next host says it failed. Its ending is shown to
  nothing.
- A weave run by several hosts over one store (decision 0047, not built)
  must first tell a command of a host that stopped from one of a host
  that runs.
