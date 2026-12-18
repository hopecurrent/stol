# Recorded replies

Real replies of the services `ask` names, one JSON file each, kept so stol's reading is tested
against what a service sends (decision 0059, points 16 and 17; plan item 40.4). Each folder is a
service: `openai` (the specification alone), `openrouter`, `ollama`, and `llama.cpp`.

`scripts/record-reply` writes each file. It asks one question written for recording and keeps the
service, its version, the date, the body sent, the status, the headers `content-type`,
`retry-after`, `retry-after-ms`, `x-request-id` and `date`, the body as it came (`body`, or
`body_text` when it is not JSON), the ending it must give (`ends`), and the extensions it shows
(`extends`). No address, key, cookie, account or user is written. Read each file before
committing it.

`tests/recorded.rs` (`STOL-ask-recorded`) checks each body against the pinned schemas in
`tests/spec/`, and that `extends` accounts for each part of a body the schemas refuse. A file is
never written by hand: a reply here came from the service named.
