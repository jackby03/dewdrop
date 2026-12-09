# AI assistant

Dewdrop does not include a model and never sends anything to a server of its own. The assistant is optional: you choose the provider, paste your key and decide which proposal to apply.

The use case is concrete: **organizing bookmarks into folders and tags**, and detecting repeated links. It is not a chat and not a reader.

## Providers

| Provider | Base address | Key |
| --------- | -------------- | ----- |
| **OpenCode Go** (default) | `https://opencode.ai/inference/go/v1` | OpenCode key with a Go subscription ([docs](https://opencode.ai/docs/console/go/)) |
| OpenAI compatible | your choice | Any server with `/chat/completions` and `/models` (OpenRouter, a local llama.cpp…) |

With OpenCode Go, the model catalogue is queried at
`https://opencode.ai/inference/go/v1/models` and the conversation at
`/chat/completions` ([reference](https://dev.opencode.ai/docs/console/api/models)). Text models work over the OpenAI protocol even though the service translates to others underneath.

## Configuring it

In the app: **Settings → AI assistant**.

1. Turn the assistant on.
2. Choose the provider (OpenCode Go or compatible).
3. Paste the API key.
4. Click **List models** and pick one (or type its identifier).
5. **Save settings**, then **Test the model**.

The key is stored in the system configuration file (outside the library, with user permissions). It is never written into articles, never synced with Git and never appears in the logs.

## Organizing

In the app: the **AI** button in the top bar.

1. Choose the scope: **the whole library** or **only bookmarks without a folder**.
2. Adjust how many bookmarks to send per request (5–200).
3. Click **Analyze**: the model returns a proposal with folders, tags and possible duplicates.
4. Review the list and click **Apply N changes**, or discard it.

Nothing is written until you click Apply, and duplicates are **never** deleted on their own: they are listed for you to review in **Health**.

## What is sent

Only the minimum needed to group: each selected bookmark's `id`, `title`, `URL`, `domain`, `folder` and `tags`. Notes, page text and your API key are **not** sent anywhere except the provider you chose.

The prompt asks for strict JSON:

```json
{
  "summary": "one sentence",
  "changes": [{ "id": "20261204T120000Z-abcdef", "folder": "Development/Rust", "tags": ["rust"] }],
  "duplicates": [{ "ids": ["id1", "id2"], "reason": "same page" }]
}
```

Dewdrop validates the response: it ignores unknown ids, normalizes paths (no `..`, at most three levels) and tags, and drops duplicate groups with fewer than two links. A broken response is shown as an error and changes nothing.

## Cost and limits

- Each analysis consumes tokens on **your** provider account.
- At most `ai.maxItems` bookmarks are sent per request (40 by default).
- Small models can propose inconsistent folders: review before applying.
- It does not work offline; the rest of the app does.

## Key-free alternatives

Folders can also be created by hand (**Folder** field in the details pane), and bookmarks imported from a browser already arrive with the browser's folder hierarchy turned into tags.
