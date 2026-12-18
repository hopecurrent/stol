# 0056 — A weave sends to a sub weave, says what it reaches, and stol ships a standard library

Date: 2026-12-17. Accepted by the owner on 2026-12-18, with two choices
of the owner's that day (points 18 and 19 of "The owner's words").
Nothing here is built, and no plan item is written yet. What is under
"The owner's words" the owner said, in a design conversation on
2026-12-17 and on accepting it. What is under "Chosen by the writer" is
the writer's reading of those words, accepted with the decision.
Changes the glossary's entry for **weave**. Adds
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

Points 1 to 17 on 2026-12-17; points 18 and 19 on 2026-12-18, when the
owner accepted the decision.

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

13. **A container is for what is unsafe, and there is something lighter
    beside it.** "if final shape is containers lets go there. but... there
    needs to be something more lightweight too. notifications, etc
    shouldn't need to go through that." And: "containers are for the unsafe
    things. a model that uses tools, e.g., but those are often not
    necessary. drafting an email, not a tool." Asking a model does not go
    through a container: "agree calling a model doesn't need to go through
    container".

14. **A weave is data, and programs are named, never held.** The writer:
    programs live in images or the standard library, named with their
    exact version, and a weave holds none. The owner: "right... that's what
    stol would need to provide, trusted containers, right? and the standard
    library, which is a set of commands it ships with, right?"

15. **A weave says what it can reach, and a person approves it.** "weave
    declares what it can reach, human approves". Of a permission model for
    weaves that are shared: "agree".

16. **The contract.** Of a weave saying what it takes and gives, so one
    can be put with another without reading it: "contract yes."

17. **How a person's own software comes into a container is a large
    question, and open.** "big question on how users get their own software
    into stol containers....? or do we just ship ones that are enough for
    any agent to do most things it needs".

18. **A person's own software comes into a container by the first two
    ways, now.** Of the three ways this decision had left open: "first
    two now". The project ships a few general images, no more than the
    design loop needs to begin with, and a threading names any image by
    its digest. The third way, a weave that lists the programs it needs
    and an image built from that list, is later. A person's own code is
    not in an image at all: it is a folder the threading opens to the
    container.

19. **One stol runs one weave.** Of whether one stol may run more than
    one weave: "stol doesn't need multiple weaves, why would it?" A sub
    weave is another stol, reached by `send`.

## Chosen by the writer

Each point is the writer's reading of the owner's words, accepted by the
owner with the decision.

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

10. **What a state does is one of three kinds, and only one needs a
    container.**

    - **Built in: no program runs.** The stol itself does it: asks a
      model, makes an HTTP request, says, waits, sends to a sub weave,
      changes a record's shape. Nothing of unknown origin is started, so
      there is no wall to build, and it is the same in every place a stol
      runs, a Worker among them. These are forms of a call the engine
      knows, as `send` is (point 3), each with what it takes and gives
      said beforehand. A notice is this kind.
    - **In a container.** Whatever runs a program: git, a test, a script,
      what a model's tool does when the tool runs a command. The program
      is in an image, and the container is the wall (decision 0029).
    - **On the device, asked for one thing at a time.** Only what must
      touch the device itself: a person's own files, a program on their
      screen. A threading that does this says so in `needs`, and it is
      what a person approves (point 16).

    A step that only moves data or calls an address is built in; a step
    that runs a program is in a container; a step that touches the device
    is native and permitted. A shell line on the device is the third kind,
    and stays possible and discouraged.

11. **The standard library is what stol ships: the built-in calls, and
    a few images it publishes.** The built-in calls are in the engine.
    The images are in a folder of this repository, `library/`, one folder
    each: the image's file, the commands it holds, the sub weaves written
    over them, their threadings and their cases of both kinds (point 8).
    A stol names an image by its digest, the hash of its content, never
    by a tag that can move, so what runs is what was read. The engine
    names none of them. The two are released together, and the library
    can leave for a repository of its own when something other than this
    project needs it.

12. **It holds what the design loop needs, and those are of both
    kinds.** Built in: asking a model, and an HTTP request. In an image:
    reading and changing a git checkout, and checking a text against
    rules. The first to be written is asking a model: its retries, its
    waits when a provider says to wait, and what it cost are its states
    and its record's fields.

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

16. **A weave says what it can reach, in its own file, and a stol
    holds it to that.** A key at a weave's top, `reaches`: the addresses
    it calls, the variables it is handed (a key is one), the images it
    runs, the sub weaves it sends to, and what of the device it touches.
    A stol refuses, at the start, a weave that does what it did not say,
    and a built-in call to an address not listed fails as a command that
    could not be started does. Whoever takes a weave in reads this list
    before it runs: `stol check` prints it, and a program over stol shows
    it to its person to approve. Approving is that program's; saying and
    holding is stol's.

17. **"Trusted" means three things a stol can show, and nothing it
    cannot.** What runs is known: an image is named by its digest. What it
    can touch is closed unless opened: a container has no network, no
    folder and no variable but those the threading hands it (decision
    0031 has this for variables). Who made it is said: an image the
    project publishes is signed by the project. A stol does not make a
    program safe; it makes what runs known, limited and attributable.

## What a host does now

Nothing: this is not built. When it is, a stol whose weave has no `send`
does exactly what it does today.

## Not decided here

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

- When a weave may list the programs it needs by name, from which an
  image is built over one of the project's: the third way of point 18,
  which the owner left for later.
- The names of the built-in forms of a call for asking a model and for
  an HTTP request, and what each takes and gives.
- How an image is signed and how a stol checks it.
- What a model's tool is, in weavecode: whether a state that asks a model
  may name tools, and how a tool that runs a command reaches a container.

## Consequences

- A weave that only sends, and whose sub weaves run in images, needs on
  a device the stol and whatever runs an image.
- `stol check` can say of a weave, before it runs, what it needs and
  where its threading's cases last passed.
- A weave can be tested whole on a device that has none of what its sub
  weaves need.
- What a command kept in files beside it becomes a record's fields, read
  at `GET /records/{id}` like any other.
- The engine gains forms of a call (`send`, and the built-in ones), three
  keys in a weave (`takes`, `gives`, `reaches`) and two in a threading,
  and `stol test` gains a way to run a threading. The engine does not
  depend on the library's images.
- A weave that uses only built-in calls runs with no container, in every
  place a stol runs, and can reach only what it lists.
