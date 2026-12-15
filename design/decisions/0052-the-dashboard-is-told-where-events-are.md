# 0052 — The dashboard is told where events are

Date: 2026-12-14. Decided by the owner. Supersedes, in part, decision
0026: that `stol dash` learns from a threading's adapters where its events
are. Point 6 of it stands: the history comes from where an adapter wrote
the events, and never from a stol.

`stol dash` guessed. It split an adapter's command line into words, looked
for `STOL_EVENTS_FILE=` and a program called `append-to-file`, and took any
address with `stol_events` in its query for a ClickHouse. A renamed script
or a command quoted another way gave an empty history and no reason.

`--events` says it: the path of an events file, or the address of a
ClickHouse, `https://host:port`. It may be given more than once. Each stol
is shown its own events from each place, by its name. With no `--events`
there is no history, and the page says how to ask for one. The threading
gains no key for it: where events are read is the dashboard's business and
not the stol's.
