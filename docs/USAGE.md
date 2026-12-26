# Usage and accounting

[简体中文](USAGE.zh-CN.md) · [Quota design](en/report/quota-management-design.md) · [Gateway](../backend/service/src/gateway/README.md)

## Metrics and time

| Metric | Meaning |
| --- | --- |
| Home totals | Current service-local calendar day |
| Key totals | Lifetime detailed and rolled-up token statistics |
| Reported tokens | Usage supplied by the upstream/adapter |
| Estimated cost | Local price rules and selected billing model, in USD |
| Cache hit rate | Total cached input tokens divided by total input tokens across the selection. A dash means there were no input tokens. |
| Day comparison | Signed change against the prior service-local day; rate changes use percentage points |

A missing sample is not zero. Sparse dated days can mean zero activity; undated legacy usage remains unknown for calendar placement. A failed statistics request shows an error rather than fabricated totals.

## Persistence and authorization

Boost keeps daily totals and per-model hourly totals in the service's local time, even after request logs are cleared. On upgrade, Boost rebuilds hourly totals from the details still available. Dated usage with no recoverable model appears under **未记录模型** (model unknown). Undated records count toward lifetime totals only. A leading `≥` marks a lower bound on the request count.

Members receive only their own keys' statistics. Administrators can access broader summaries. Frontend filtering is not an authorization boundary.

## Settlement and budgets

A server trace/key identity deduplicates finalization. Request logs and token statistics commit atomically; wallet request charges deduct once under an immediate transaction. A new logical server request remains separately billable.

Rate, concurrency and cumulative budgets are different controls. Token-limited text requests need a positive output bound for conservative reservation; provider-hidden context/media and cross-process/crash-safe reservations have additional limits. Local cost remains an estimate until reconciled with a supported provider bill.

## Compare models on the Keys page

1. Click a summary metric or expand **Usage details** to open the full-width heatmap. Scroll horizontally to see earlier dates. The four summary cards keep their lifetime totals.
2. The date card follows the pointer and switches sides when it runs out of room. Double-click any date to pin that day. For a range, click a day, then move the pointer or use the arrow keys in either direction to preview trends, usage and estimated costs by model. A white outline marks each day in the range, including both endpoints. Click again or press Enter to pin the range. The 3-, 7- and 30-day shortcuts count back from the selected end date.
3. Click curves or entries in the card's legend to compare multiple models. Select estimated cost, requests, tokens or cache hit rate from the summary cards. The exclamation icon opens the controls guide.

Source: [daily history](../backend/core/src/storage/usage_history.rs), [token statistics](../backend/core/src/storage/request_token_stats.rs), [settlement](../backend/core/src/storage/request_logs.rs), [pricing](../backend/service/src/quota/model_pricing.rs).
