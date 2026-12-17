# 0056 — A weave sends to a sub weave, and stol has a standard library of them

Date: 2026-12-17. Proposed, for the owner to mark up: nothing here is
built, and no plan item is written, until the owner has read it. What is
under "The owner's words" the owner said that day, in a design
conversation. What is under "Chosen by the writer" the owner has not
settled, and may change. Changes the glossary's entry for **weave**. Adds
to decisions 0029 (a weave's image), 0044 (a stol serves its records),
0046 (a weave says; an adapter hears) and 0048 (how a record rests).

## Context

A call is where a stol touches something that is not a stol: one command,
`run`, `take` or `query`. What the command is belongs to the threading.
In practice a command is a shell script, and a shell script runs where
its shell and its tools are. Read 2026-12-17: making stol run a line on
Windows took two reviews to get an argument through Git's `sh` unchanged,
and a weave's commands that are shell scripts still need that `sh` there.

Commands also keep facts they have no place for. A command that asks a
model keeps its retries, its waits, its locks and what it cost in files
beside it. Those are states and fields: what a weave is for.

What a stol already has, read from the tree that day:

- A threading says where a weave runs, its port, its token, the image
  its commands run in and the variables that image is handed.
- A stol takes a record at `POST /records` and gives it back at
  `GET /records/{id}` (decision 0044).
- A state says how a record held there has come to rest: `finished`,
  `failed`, `returned` or `forwarded` (decision 0048).
- A weave says, and whoever the threading names hears (decision 0046).

## The owner's words

All on 2026-12-17.

1. **stol comes with what a weave needs to run on more than one
   system.** "I want stol to come with build in adapters that have
   backends on more than one platform. to enable cross platform weaves".
   And of a command on a device: "http is one thing, but local commands
   we need to wrap that better so it's platform agnostic, and each device
   simply presents what it can".

2. **A shell is one of them, and discouraged.** "a shell might be an
   adapter, but generally discouraged for portability..., a 'container'
   might be one, with it's own needs".

3. **Each says where it runs. None is promised everywhere.** The writer
   had written that a weave using only what stol comes with would run in
   every place. The owner: "no, each adapter just says where it runs."

4. **Containers hold most of them.** "I'm guessing i'll have containers
   that each come with their own capabilities and are of various sizes,
   eventually. and those will host a set of adapters each. then there's a
   set of adapters that are maintained for each platform". And: "container
   is probably fine. i didn't want the weight of what runs the container
   is all."

5. **One says what it needs; where it was tried is a fact about it.** The
   writer proposed that each declare what it needs, and list the systems
   it was tested on as a fact, not as what it is. The owner: "ok, good."

6. **stol knows nothing of who uses it.** "stol doesn't know about
   thread-flow, ever. thread-flow using stol is to keep thread-flow higher
   level. stol beingthe lower level specialist."

7. **This is stol's standard library, and a second purpose of stol.**
   "that gives stol two (not one!) main purpose. so, stol's adapters could
   be an entirely different project too. if there were such a thing. and i
   see it as a necessary part of stol, basically it's standard library."

8. **It holds what the design loop needs, and no more.** "cap 'standard
   library' to what design-loop needs".

9. **They are sub weaves, and the contract comes first.** "contract first
   is fine, i wanted to treat them as 'sub weaves' initially, so the
   threading we have now would hopefully give some insight".

10. **The glossary need not say a weave is not stols chained together.**
    Of that clause in the entry for **weave**: "it doesn't need to say
    that".

11. **A threading comes with its tests.** The writer had proposed a key
    `tried` in a threading, the systems it was run on, written by hand.
    The owner: "not sure about tried. i want threadings to come with
    built in tests and q/a. maybe it can go there." And: "clearly need a
    way to mock things out for basic q/a and testing right."

12. **How much of a test harness stol gives is open.** "not sure how much
    stol will provide as far as a test harness. but i think it makes sense
    to think about it like that. possibly comes with a scaffolding
    framework for weaves. or as separate project once your weave is up and
    running, idk."

## Chosen by the writer

Each point is the writer's reading of the owner's words, and the owner
may change it.

1. **The word is "sub weave".** A sub weave is a weave that another weave
   sends a record to and waits for. It is an ordinary weave: its own
   file, its own stol, its own threading. "Adapter" keeps the one meaning
   decision 0046 gave it, who hears what a stol says, and is not used for
   this.

2. **A weave names a sub weave; the threading says where it is.** A weave
   stays data and names no address. A threading gains a key `weaves`:
   each sub weave by the name the weave uses, with the address and the
   token of the stol that runs it, written as an adapter's `url` and
   `headers` are.

   ```json
   {
     "weave": "design-loop.stol.json",
     "weaves": {
       "ask-a-model": {
         "url":   { "env": "ASK_URL" },
         "token": { "env": "ASK_TOKEN" }
       }
     }
   }
   ```

3. **A fourth form of a call: `send`.** A state with `"send":
   "ask-a-model"` posts its record to that sub weave and waits until it
   comes to rest there. It is a call: the weave waits for it, and how it
   ended chooses the way out. `run`, `take` and `query` stay as they are,
   a command.

4. **The four kinds of rest are how a `send` ends.** A way out of a state
   that sends names the rest it answers to, where a command's way out
   names `completed` or `failed`:

   ```json
   "asking": {
     "send": "ask-a-model",
     "move": [
       { "finished": "answered" },
       { "returned": "needs-more" },
       { "failed":   "broken" }
     ]
   }
   ```

   `returned` is an answer, not an error (decision 0048): the sub weave
   asks its sender for more. A sub weave that rests `forwarded` has
   handed the record on, and the sender is told so. A record that has not
   come to rest when the state's time limit passes has failed, as a
   command still running at its limit has.

5. **What comes back replaces the record's named fields.** The sub
   weave's record, as it is at rest, is laid over the sender's as a patch
   is (RFC 7396), so the fields the sub weave set are set and the rest
   stand. The ways out read them with `when`, as they read any field.

6. **A weave says what a record arrives with and what it rests with.**
   Two keys at a weave's top, each a list of fields with a type: `takes`,
   what a record must hold to be posted, and on each state that rests,
   `gives`, what the record holds there. A stol refuses a post that lacks
   a field of `takes`. `stol check` reads a weave with the weaves it
   sends to, and says where a field one gives is not a field the other
   takes. This is the contract: a record in, in a shape said beforehand,
   and a rest out, of four kinds, in a shape said beforehand.

7. **A threading says what the weave needs there.** A key `needs`: each
   thing the weave's commands need on the device, by name and, where it
   matters, the least version, as `"git": "2.32"`. A weave whose commands
   all run in its image needs the image and whatever runs it, and nothing
   else. A stol that starts on a device missing one of them does not
   start, and says which, as a command that is not found does today.

8. **A threading has cases of its own, and where it was tried is what
   they leave behind.** Two kinds of case, and the second is new:

   - **A weave's cases**, as `stol test` runs them today (decision 0042):
     in process, no command run, each command ended as the case says. A
     `send` is stood in for the same way: the case says how the sub weave
     rested and what it gave. This is the mock. It needs no device and
     nothing a sub weave needs, and it is exact, because what a sub weave
     takes and gives is said beforehand (point 6).
   - **A threading's cases**, run by `stol test --host <threading>`: the
     same cases, with the commands and the sub weaves this threading
     names run for real on this device. A case says which of them are
     real and which are stood in for, so a case may run a real command
     against a stood-in model. They show that the device has what the
     weave needs and that each command does here what the weave's cases
     assume.

   A run of a threading's cases writes what it found beside the
   threading: the system, its version, the day, each case and how it
   went. Nobody writes that by hand, `stol check` prints it, and no stol
   refuses to start for lack of it. That file is what `tried` was.

9. **How the sender learns of the rest.** The sender asks, at
   `GET /records/{id}`, until the record rests, waiting longer each time.
   Where the sub weave's threading names the sender as an adapter that
   hears its rests, the sender is told at once and asks no more. Asking
   is the floor, and always works; being told is quicker.

10. **A sub weave ends in calls.** Something still touches what is not a
    stol: a sub weave's own states run commands, in its image (decision
    0029) or on the device. Sub weaves give the contract and the order of
    things; commands and images do the work. The shell line stays a
    command like any other, and a threading that runs one says in `needs`
    that it needs `sh`.

11. **The standard library is a folder of this repository.** `library/`,
    one folder for each sub weave: its weave, its threading for each
    place it runs, its image's file, and its cases of both kinds (point 8). The engine reads none of it and names none
    of it: a sub weave of the library is reached as any other is, by what
    a threading says. The two are released together, and the library can
    leave for a repository of its own when something other than this
    project needs it.

12. **Its first four are what the design loop's commands do.** Ask a
    model. Make an HTTP request. Read and change a git checkout. Check a
    text against rules. The first to be written is asking a model: its
    retries, its waits when a provider says to wait, and what it cost are
    its states and its record's fields.

13. **Changing a record's shape between calls is the language's, not a
    sub weave's.** Much of what a command does today is to pick fields
    out of one answer and lay them into the next request. That belongs in
    weavecode's expressions. What is missing there is found when the
    first sub weave is written, and is its own decision.

14. **Images are small and are started for each command.** A command
    written for the library is one program, and its image holds that
    program and little else. A container is started for a command and
    ends with it, as decision 0029 has it. Nothing that stays running
    inside a container is added until a measured weave is too slow
    without it.

15. **The glossary's entry for weave loses its last clause.** "Not the
    records, and not stols chained together (decisions 0003, 0022, 0030)"
    becomes "Not the records". Decision 0048's point 11 stands as it
    reads for `forwarded`: a state that rests `forwarded` still names
    nowhere, and whoever reads it decides where the record goes. Its
    reason, that a weave is not stols chained together, no longer holds,
    and whether a threading may say where a forwarded record goes is not
    decided here.

## What a host does now

Nothing: this is not built. When it is, a stol whose weave has no `send`
does exactly what it does today.

## Not decided here

- Whether one stol may run more than one weave, so that a weave and the
  sub weaves it sends to share a process, a port and a store. Today each
  weave is one stol.
- Whether a stol starts the sub weaves its threading names, or only
  reaches ones already running.
- How a sub weave's version is named and held to, as an image is held to
  by its digest.
- Whether a Worker, which runs no command (decision 0045), may `send`.
- What a sender does with the sub weave's record once it has rested:
  leaves it held there, or lets go of it.
- What a run of a threading's cases names a system by, and the form of
  the file it writes.
- Whether stol makes the first files of a new weave, its threading and
  its cases, for a person to fill in, and whether that is part of stol
  or a project of its own.
- What stands in for the world past the last command: a model's answer,
  an HTTP server. A threading's case that stands in for a command covers
  it; whether the library gives stand-ins of its own is open.
- The types `takes` and `gives` may write.

## Consequences

- A weave that only sends, and whose sub weaves run in images, needs on
  a device the stol and whatever runs an image.
- `stol check` can say of a weave, before it runs, what it needs and
  where its threading's cases last passed.
- A weave can be tested whole on a device that has none of what its sub
  weaves need.
- What a command kept in files beside it becomes a record's fields, read
  at `GET /records/{id}` like any other.
- The engine gains one form of a call, two keys in a weave and two in
  a threading, and `stol test` gains a way to run a threading. The library gains everything else, and the engine does
  not depend on it.
