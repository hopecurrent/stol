# schema — JSON Schemas, for an editor

JSON Schema, draft 2020-12, for the three files a person writes for stol:
a **weave** (`weavecode.schema.json`), a **threading**
(`threading.schema.json`) and a **case** of `stol test`
(`case.schema.json`). They give an editor completion, a description of
each key on hover, and the faults of shape: a key not known, a value of
the wrong type, a way out that goes nowhere.

They are written by hand, and they are not the check. The readers in the
Rust are the authority (decision 0051): where a schema and stol disagree,
the schema is the bug. Run `stol check` before a weave is deployed: what
needs the whole weave, a start that is no state or a way out that can
never be taken, only it says.

`testdata/` holds files stol reads (`ok/`) and files it refuses (`bad/`),
and `crates/server/tests/schema.rs` holds the schemas to them, to the
examples and to what stol reads. A change to what stol reads changes the
schema and adds a fixture here.

## Picking the schema up

A weave or a threading may say where its schema is, with `"$schema"` at
the top (decision 0032). An editor that reads JSON Schema, as VS Code,
a JetBrains editor and `vscode-json-languageserver` do, then finds it with
nothing set up:

```json
{
  "$schema": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/weavecode.schema.json",
  "weavecode": 0.1,
  "start": "queued",
  "state": { … }
}
```

and in a threading, `"$schema":
"https://raw.githubusercontent.com/hopecurrent/stol/main/schema/threading.schema.json"`.
`stol check`, a stol and the schemas read the key and set it
aside; a `$schema` that is not a string is a fault, and anywhere but the
top it is a key not known there. The weave's SHA-256 in `/health` is of
its bytes, so the line changes it.

Or map the schema to the file's name in the editor, and add nothing to
the file. In VS Code, in `.vscode/settings.json`:

```json
"json.schemas": [
  { "fileMatch": ["*.stol.json"],
    "url": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/weavecode.schema.json" },
  { "fileMatch": ["threading*.json"],
    "url": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/threading.schema.json" },
  { "fileMatch": ["**/test/cases/**/*.json"],
    "url": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/case.schema.json" }
]
```

`url` may be a path in the workspace instead, as `./schema/weavecode.schema.json`
in stol itself. A JetBrains editor maps a schema to a file pattern under
Settings, Languages & Frameworks, Schemas and DTDs, JSON Schema Mappings;
an editor that runs `vscode-json-languageserver`, as Neovim and Helix can,
takes the same `json.schemas` setting. A weave's file is named
`<name>.stol.json` (decision 0026, point 8), as every weave under
`examples/` is, and the stol started from it is called `<name>`. A weave
named otherwise is still read everywhere: list its name in `fileMatch`.
A threading's name has no rule: list yours. A case takes no `$schema`: map
its folder, as above.
