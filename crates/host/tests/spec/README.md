# The pinned schemas

`chat-completions.schemas.json` holds the six schemas `design/what-ask-follows.md` names
(`CreateChatCompletionRequest`, `CreateChatCompletionResponse`, `ChatCompletionResponseMessage`,
`CompletionUsage`, `Error`, `ErrorResponse`) and every schema they reference, copied unchanged
from `components.schemas` of `openapi.yaml` in
[openai/openai-openapi](https://github.com/openai/openai-openapi) at commit
`6cb34f093610f5c3885658754b398ff7a58eb730` (OpenAPI 3.1.0, `info.version` 2.3.0), taken
2026-12-18. The commit is also written in the file, under `x-source`. The document is under the
MIT licence; its notice is `LICENSE` beside this file.

Moving the pin is a change of its own: the note's pin, this copy, and every recorded reply checked
again (decision 0059, "Consequences").
