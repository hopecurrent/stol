# Running a stol

You start a stol from a weave's file, `stol <weave>`, or from a threading,
`stol --host <threading>`. This guide says what a threading holds, what a
stol serves, how it fails, and where it runs. [Weavecode](weavecode.md)
says what a weave holds.

## A threading

A threading is everything you tell a host, as data: how to deploy one
weave in one place. This is [`examples/dev.json`](../examples/dev.json),
the threading of
[`examples/weaves/dev.stol.json`](../examples/weaves/dev.stol.json):

```json
{
  "weave": "weaves/dev.stol.json",
  "port": 3000,
  "data": "dev.journal",
  "leaves": {
    "work": { "command": "scripts/work", "limit": "10m" },
    "check": { "command": "scripts/check", "limit": "10m" }
  }
}
```

| key | what it says |
|---|---|
| `weave` | the weave's file, found from the threading's folder |
| `port` | the port; 3000 when no one says |
| `listen` | the address; `127.0.0.1` when no one says |
| `data` | the file that keeps the records, so a restart loses none; memory when no one says |
| `leaves` | each command by name: what runs, and its time limit (thirty minutes when no one says) |
| `token` | the variable holding the one shared token, `{ "env": "STOL_TOKEN" }`; every request but `GET /health` then needs `Authorization: Bearer <token>` |
| `adapters` | who receives the events: a command, or an address, each with what it `hears`: `"trace"` for the six, one of their types, or a name the weave says ([`adapters/`](../adapters)) |
| `log_keep` | how much of a command's stderr a record's log keeps; 8 KB when no one says |
| `image` | the weave's image: on a laptop each command runs in a new container of it |
| `variables` | the variables a laptop hands that container |

A key the threading does not know is an error, and the host says every
key it knows. The flags `--weave`, `--port`, `--listen`, `--data` and
`--run <name>=<command>` each say one of these, and a flag given beside
`--host` stands over the file.

### One stol for each `data`

One stol at a time keeps its records in a file. While a stol runs with
`data`, it holds a lock on a small file beside it, named as the `data`
file with `.lock` added: `dev.journal.lock` beside `dev.journal`. A
second stol started over the same file does not start, and says another
stol is running with its records there. The lock file holds nothing, and
is left behind when the stol stops; a stol that was killed leaves it too,
and it stops no one, since the lock ends with the stol that held it. The
records file itself is not locked: a program can read it, or copy it
for a backup, while the stol runs. On Windows the stol holds it open to
write, so a program that asks that no other program be writing the file
is refused; copying it, and most programs that read it, are not. A stol
whose `data` is in a folder it cannot write to does not start, as it
cannot make the lock file there. Nor does one whose `data` is on a file
system that refuses the lock, as an NFSv3 mount with no lock daemon and
some SMB and AFP mounts do: it says the lock file cannot be locked. A
stol with no `data` keeps its records in memory and takes no lock.

The lock file is found by the records file's full path, its links
resolved, so a symbolic link to the file finds the same lock. Where the
system cannot resolve the path, as on some RAM disks and network drives
on Windows, it is named from the path as given, beside the file, and a
symbolic link to the file itself finds another.

Do not shorten the records file, or put an older copy in its place, while
the stol runs. A stol that finds its file shorter than what it wrote
writes nothing more: every request that would change a record fails, and
says so, until the stol is started again, when it reads the file as it
is then.

### Where the host finds a command

The host looks for a command first in the threading's `leaves`, then for
the file named for it in a `leaves` folder beside the weave. The machine's
command path is never searched. A host with no command for a state that
runs one does not start, and says where it looked.

### Who can reach it

A host listens on `127.0.0.1` unless you tell it another address: anyone
who can reach the port can post a record, and so have a command run.
`--listen 0.0.0.0` listens on every interface.

### A stol an app starts

A program that starts a stol passes `--stop-with-stdin`, gives it a pipe
as its standard input, and holds the other end open. When that end closes,
because the program closed it or ended, even by a forced shutdown, the
stol stops as it does when asked to stop, and forces a shutdown of the
commands still running.

## What a stol serves

| request | what it does |
|---|---|
| `POST /records` | holds the body as a record; `?state=<state>` names where |
| `GET /records` | every record held, each `{"id","state","since","record"}` |
| `GET /records?state=<state>` | only the records in that state |
| `GET /records/{id}` | one record, with its log |
| `PATCH /records/{id}` | changes fields of the record, never its state; replies with the record |
| `DELETE /records/{id}` | the record is no longer held |
| `GET /weave` | the weave this stol runs, as the stol received it |
| `GET /health` | running, the build, the weavecode version, the weave's name and SHA-256; needs no token |
| `GET /.well-known/stol.json` | the manifest |

The body of a post is the record itself, any JSON object.
`Idempotency-Key` is the post's own ID, a string in double quotes: the
same key sent again gets the same answer as the first time, and the stol
holds no second record. With no key, every post is a new record.

The body of a patch is a JSON object, laid over the record as a JSON Merge
Patch (RFC 7396): it sets a field given, and removes a field given as
`null`. A patch cannot name a state. After it the stol tries the ways out
of the record's state again, so a record that waits in a state with no
command moves when a `when` now holds:

```bash
curl -X PATCH localhost:3000/records/1 -H 'content-type: application/json' \
  -d '{"answer":"ship it"}'
curl -X DELETE localhost:3000/records/1
```

The stol refuses a patch with 409 while the command of the record's state
is running: the command already has the record from before the patch. It
does not refuse a delete: the stol lets the record go at once and forces a
shutdown of the command (a Worker runs none), whose ending moves nothing.
The stol says a delete as the event `gone`, with the reason `Deleted`.
`PUT` is not served.

Six events, as CloudEvents, go to the adapters that hear `trace` or
their type: a record posted, refused, moved or gone, and a command
started or ended. What a way out says goes, as `stol.record.said`, to the
adapters that hear its name. Each carries the fields of its record that
the weave names, up to 16 KiB. An adapter that fails stops nothing; a
stol does not start with an adapter that hears nothing, or hears a name
its weave never says, and `stol check --host` says both.

`stol dash <threading>…` serves one page on `127.0.0.1:3001` that shows
each stol's health, its drawing with the records in each state, a record's
log, and, when `--events` names an events file or the address of a
ClickHouse, what happened. It reads ClickHouse as the reader
`CLICKHOUSE_READER_USER` and `CLICKHOUSE_READER_KEY` hold
([`adapters/README.md`](../adapters/README.md)).

## When a stol fails

Three things can fail, and each gets its own reply. **Input** goes back to
the caller: the record is not held, and the reply says why. A **local**
failure (the store) fails the step, and the stol keeps no move. A
**construction** failure stops the process: a stol either starts valid, or
does not start, and it says every fault it found.

Nothing fails quietly. No fourth result means "nothing happened".

A command still running when the stol stops is never run again. When the
stol starts again over the same `data`, it says that command failed, so
the record takes its `failed` way out, or the stol lets the record go when
the state writes none (decision 0053). A weave that wants another try
writes a way back.

## Where a stol runs

A weave runs in each of these places; what differs is the threading. A
Cloudflare Worker, like a web page, makes requests. It runs no command
(decision 0045), so it runs only a weave whose every state's leaf is a
request. A weave with a state that runs a command does not start there:
the Worker, `scripts/deploy` and `stol check --host` (for a threading with
a `wrangler.jsonc` beside it) each refuse it, naming every such state. No
leaf is a request until plan item 29.1 lands, so today a Worker runs a
weave with no command.

| place | how far the proof goes |
|---|---|
| a laptop, the `stol` binary | `./check` on every commit; the examples by hand |
| a laptop, each command in the weave's image | by test, and once with real Docker |
| Fly.io: the host inside the weave's image | the image run locally the way Fly.io would (`scripts/test-fly-image`); no real deploy |
| a Cloudflare Worker: one Durable Object, no command | the host by test, natively; never on Cloudflare |

`scripts/deploy <directory> fly|cloudflare` deploys a weave's directory
and asks the place's `GET /health` until it serves that weave; it has made
dry runs only. [`design/hosts.md`](../design/hosts.md) sets the places
side by side, [the issues example](../examples/issues/README.md) runs one
weave with its command in a container and on Fly.io, and
[`crates/worker/wrangler.jsonc`](../crates/worker/wrangler.jsonc) is a
Worker's configuration.

A store saved before 2026-12-10 is not read: remove the journal file named
by `data`, and on a Worker the object's storage, before upgrading.
