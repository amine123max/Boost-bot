# Client configuration

[简体中文](../../zh-CN/report/Boost客户端配置.md) · [Configuration](../../CONFIGURATION.md)

## Credentials and endpoints

Create a platform key in Boost. Clients use this key, not an upstream provider secret or the internal RPC credential. New keys are 64 random hexadecimal characters without a prefix; existing keys remain compatible.

| Setting | Local default | Meaning |
| --- | --- | --- |
| Model Base URL | `http://localhost:12580/v1` | Service inference gateway |
| Browser entry | `http://localhost:12000` | Web management |
| Client secret | User-created platform key | Authorized model access |
| Model ID | Configured platform model | Must have an eligible source mapping |

Use the runtime address and available model shown by Boost when ports or remote deployment differ. Verify one authorized request and inspect its model, source and status in request logs.

## Codex desktop and CLI

Make `BOOST_API_KEY` available to the process that launches Codex. Merge the example into `~/.codex/config.toml` or the file under `CODEX_HOME`. Use the exact model ID and put the first three settings before any table header.

```toml
model_provider = "Boost"
model = "YOUR_AVAILABLE_MODEL"
model_catalog_json = "./models_cache.json"

[model_providers.Boost]
name = "Boost"
base_url = "http://localhost:12580/v1"
wire_api = "responses"
env_key = "BOOST_API_KEY"
requires_openai_auth = false
```

The provider identifier is case-sensitive. Keep its spelling consistent in both places. For model switching, leave the model binding empty on the Boost key and set reasoning to follow the request.

1. In Boost Desktop, import remote models under **Models**. With the Boost provider selected, importing or editing models updates `models_cache.json` next to `config.toml` and sets the top-level `model_catalog_json`. If the setting already points to a different file, use **Sync to Codex** to switch it explicitly.
2. With Boost Web, export the model cache and save it as `models_cache.json` beside the client's `config.toml`. Export again after model changes.
3. Restart Codex. Choose the model in the lower-right picker or run `/model` in the CLI. The picker shows visible models. A working request also requires an enabled source and permission to use the model. Check the model ID and status in Boost's request log.

The key editor uses each bound model's declared reasoning levels, including `max` and `ultra` where available. For the Codex backend, Ultra uses the model's `multi_agent_reasoning_effort` when supported, then `max` or the last available ordinary level. Compatible upstreams can accept `ultra` directly. [Codex configuration](https://developers.openai.com/codex/config-reference/) · [Codex effort resolution](https://github.com/openai/codex/blob/rust-v0.177.1/codex-rs/protocol/src/openai_models/reasoning_effort.rs)

## Model sources and prices

Account pools and aggregate connections own their mappings separately. Remote discovery must use the selected source. Aggregate discovery does not create account-pool assignments, and warmup uses the target account's upstream model.

Official price synchronization updates each provider independently and preserves custom rules and the last successful result on failure. Displayed USD costs are estimates. TokenRhythm quotations use the configured supported models and a dated CNY/USD reference rate; missing/invalid quotations retain prior values. Image, audio, tools and other non-text charges require the provider bill.

## Other clients and images

OpenAI-compatible clients use the gateway Base URL, platform key and a routed model. Responses, Chat Completions, image generation and image editing depend on upstream support. Multipart image edits retain uploaded bytes; streaming image events require a compatible upstream. A configured text action must not silently replace an image route.

Sources: [client configuration reference](https://developers.openai.com/codex/config-reference/) for Codex fields; Boost behavior is defined by [typed clients](../../../frontend/src/lib/api/) and [gateway adapters](../../../backend/service/src/gateway/).
