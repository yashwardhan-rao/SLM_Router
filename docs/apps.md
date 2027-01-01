# Apps and API

[← README](../README.md)

## Ask from the terminal

From any terminal (any shell, PowerShell 5.1 included), run the command below. If no router is running, `ask` starts one just for that question, which first loads the model, so this works even before you start it.

```sh
slm-router ask "What is the capital of France?"
```

It prints the answer, then which tier answered and why:

```
Paris.
tier=local reason=default failed_over=false 0.8 s
```

- `--model local`, `--model cloud` or `--model <tier name>` forces a tier.
- `--session ID` keeps follow-up questions on one tier.
- `--url` points it at a router other than the one in your config.
- When your prompts are saved (`log.prompts_path`) and a cloud tier exists, a local answer is followed by `Not good enough? Mark it:  slm-router label cloud --id <id>` (on stderr), which labels that exact answer for `calibrate`. Prompts the router does not save (private, or over `complex_prompt_tokens`) get no hint.
- Pipe text in to ask about it (since 1.4.0): `cat notes.md | slm-router ask "summarise this"` sends the question, a blank line, then the file. Leave the question out to send only the piped text. `ask` reads any stdin that is not a terminal to its end, so in a script whose stdin is not meant for `ask`, give it an empty one: `< /dev/null` in bash, `< NUL` in cmd, `$null | slm-router ask ...` in PowerShell. Without it, `while read -r q; do slm-router ask "$q"; done < questions.txt` asks once, with every remaining line added to the first question, and a stdin that is never closed makes `ask` wait. PowerShell 5.1 can turn non-ASCII characters in piped text into `?`; PowerShell 7 does not.

Every reply the router relays also carries an `x-slm-router-tier` header and an `x-slm-router-reason` header, so your own apps can see the same thing. Since 1.4.0 it also carries `x-slm-router-request-id`, the request's id in the log, so an app can mark the answer it got with `slm-router label local|cloud --id <id>` (with `log.prompts_path` set) instead of the newest one.

## curl and SDKs

With curl. In Windows PowerShell 5.1, `curl` means `Invoke-WebRequest`, so this example needs Git Bash or WSL there.

```sh
curl http://127.0.0.1:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "X-Session-Id: demo-1" \
  -d '{"model": "slm-router/auto", "messages": [{"role": "user", "content": "What is the capital of France?"}]}'
```

With the OpenAI Python SDK, change only `base_url`:

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="unused-on-loopback")
reply = client.chat.completions.create(
    model="slm-router/auto",   # or slm-router/local, slm-router/cloud, slm-router/<tier>; a name without slm-router/ means auto
    messages=[{"role": "user", "content": "Explain how CUDA warp divergence affects kernel throughput."}],
)
print(reply.model, reply.choices[0].message.content)
```

## Point your apps at it

Each app below takes the router as an OpenAI-compatible server. Use the port in your `server.bind` (8080 here), the model `slm-router/auto` (or `slm-router/local`, `slm-router/cloud`), and your `ROUTER_API_KEY` as the key, or any text when the router has none, since some apps refuse an empty key. The field names are from each app's docs as of December 2026.

- **Open WebUI:** **Settings > Connections** (admin section), click **+**, choose **OpenAI-Compatible (Chat Completions)**, fill in **URL** `http://127.0.0.1:8080/v1` and **API Key**, then **Save**. It reads the models from `/v1/models`. If Open WebUI runs in Docker, `127.0.0.1` is the container: use `http://host.docker.internal:8080/v1` (on Linux, also run the container with `--add-host=host.docker.internal:host-gateway`). If that is refused, set `bind = "0.0.0.0:8080"` under `[server]`, set `ROUTER_API_KEY` (in the `.env` beside the config works), and run `slm-router restart`.
- **Continue** (`config.yaml`):

  ```yaml
  models:
    - name: slm-router
      provider: openai
      model: slm-router/auto
      apiBase: http://127.0.0.1:8080/v1
      apiKey: unused-on-loopback
  ```

- **Aider:** it needs the `openai/` prefix in front of the model name.

  ```sh
  export OPENAI_API_BASE=http://127.0.0.1:8080/v1   # Windows: setx OPENAI_API_BASE ..., then a new shell
  export OPENAI_API_KEY=unused-on-loopback
  aider --model openai/slm-router/auto
  ```

- **Cline:** in its settings, set **API Provider** to "OpenAI Compatible", **Base URL** to `http://127.0.0.1:8080/v1`, **API Key**, and **Model** to `slm-router/auto`.

## Headers and endpoints

**Request headers:** `X-Session-Id` (explicit session for pinning, 1 to 128 ASCII characters; anything else is ignored), `X-Router-Policy` (narrow an `auto` config for one request; naming the other policy under `local-only` or `cloud-only` is a 400 `policy_conflict`), `Authorization: Bearer $ROUTER_API_KEY` (when set). The client's `Authorization` header is never forwarded upstream.

**Endpoints:** `POST /v1/chat/completions`, `POST /v1/responses` (streaming and non-streaming), `GET /v1/models` (lists `slm-router/auto`, the `slm-router/local` and `slm-router/cloud` aliases that resolve, and every tier name), `GET /health` (each tier's circuit breaker; calls no model) and `GET /api/requests?limit=N` (the newest log rows, which the dashboard reads). All of them need the bearer token when one is set. Any other path is a 404 `unknown_url`, and a wrong method a 405 `method_not_allowed`, both with an OpenAI error body. A missing or wrong bearer token is a 401 `invalid_api_key`, and a chat message whose role is not `system`, `developer`, `user`, `assistant`, `tool` or `function` is a 400 `invalid_value` (since 1.6.0; it used to be forwarded). Ollama ignores `n` and returns one choice, so `n` > 1 works only on a cloud tier. The router speaks to servers and CLIs, not browsers: it sends no CORS headers, so a web page cannot read its replies. A page can still send it a request, which may cost cloud tokens, unless `ROUTER_API_KEY` is set.

## `/v1/responses` details

- The body is forwarded with the same fields, in the same order. Only `model` is rewritten, and a tier's `reasoning_effort` and `max_completion_tokens` are added when the client sets none. Routing, pinning, failover and logging work as for chat. Usage comes from `usage.input_tokens` / `output_tokens`, or from the `response.completed` event when streaming.
- Stateful requests (`previous_response_id`, `conversation`, `store: true`, `background: true`, a stored `prompt` or an `item_reference` input item) go only to a `stateful` tier: the cloud, in the two-tier form. Forced local or `local-only` returns 400 `stateful_requires_cloud`. A `null` or `false` value is not stateful.
- The `[local]` + `[cloud]` form counts the cloud as stateful, but Groq is not: it rejects `store` with a 400, so with the example config stateful requests fail there. For chains, use the `[[tier]]` form with a stateful tier such as the OpenAI preset.
- Stateful chains must start on cloud. If the first turn was served locally and a later turn sends its `previous_response_id`, the cloud's own error (usually 404) is relayed unchanged. Once a session reaches cloud, its pin keeps it there.
- An upstream without `/v1/responses` (404 or 405 without an OpenAI error body) yields 501 `responses_unsupported`, which never triggers failover.
- A stream that breaks mid-way ends with an `event: error` frame, code `stream_interrupted`. So does one whose reader paused for longer than `read_timeout_ms`.
- `GET` and `DELETE /v1/responses/{id}` are not proxied.

Full behaviour, including token estimation, the classifier's feature spec and its binary format, is in [SPEC.md](../SPEC.md).
