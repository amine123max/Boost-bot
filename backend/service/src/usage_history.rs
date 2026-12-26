use crate::{storage_helpers, RpcActor};
use boost_core::rpc::types::{
    DashboardTokenUsageResult, UsageHistoryDay, UsageHistoryModel, UsageHistoryResult,
    UsageModelHour, UsageModelHoursResult,
};
use boost_core::storage::TokenUsageRollup;
use chrono::{NaiveDate, Timelike};

fn history_owner(actor: &RpcActor) -> Result<Option<&str>, String> {
    if actor.is_admin() {
        Ok(None)
    } else {
        actor
            .user_id
            .as_deref()
            .map(Some)
            .ok_or_else(|| "permission_denied: usage history requires a user session".to_string())
    }
}

pub(crate) fn read(actor: &RpcActor, keys_only: bool) -> Result<UsageHistoryResult, String> {
    let user_id = history_owner(actor)?;
    crate::initialize_storage_if_needed()?;
    let storage =
        storage_helpers::open_storage().ok_or_else(|| "open storage failed".to_string())?;
    let mut history = storage
        .read_usage_history(keys_only, user_id)
        .map_err(|err| format!("read usage history failed: {err}"))?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let today_usage = history
        .days
        .iter()
        .find(|(day, _)| day == &today)
        .map(|(_, usage)| response_usage(usage))
        .unwrap_or_default();
    Ok(UsageHistoryResult {
        today,
        today_usage,
        totals: response_usage(&history.totals),
        days: history
            .days
            .iter()
            .map(|(day, usage)| UsageHistoryDay {
                day: day.clone(),
                usage: response_usage(usage),
                models: history
                    .models_by_day
                    .remove(day)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(model, usage)| response_model(model, usage))
                    .collect(),
            })
            .collect(),
        has_undated_history: history.has_undated_history,
    })
}

fn response_model(model: String, usage: TokenUsageRollup) -> UsageHistoryModel {
    UsageHistoryModel {
        model,
        request_count: usage.request_count,
        input_tokens: usage.input_tokens,
        cached_input_tokens: usage.cached_input_tokens,
        total_tokens: usage.total_tokens,
        estimated_cost_usd: usage.estimated_cost_usd,
    }
}

pub(crate) fn model_hours(
    actor: &RpcActor,
    start: &str,
    end: &str,
) -> Result<UsageModelHoursResult, String> {
    let user_id = history_owner(actor)?;
    let parse = |s: &str| {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| "invalid usage date".to_string())
    };
    let (start, end) = (parse(start)?, parse(end)?);
    if !(0..7).contains(&(end - start).num_days()) {
        return Err("hourly usage requires a range of 1 to 7 days".into());
    }
    crate::initialize_storage_if_needed()?;
    let storage =
        storage_helpers::open_storage().ok_or_else(|| "open storage failed".to_string())?;
    let hours = storage
        .read_usage_model_hours(user_id, &start.to_string(), &end.to_string())
        .map_err(|err| format!("read hourly model usage failed: {err}"))?
        .into_iter()
        .map(|(day, hour, model, usage)| UsageModelHour {
            day,
            hour,
            usage: response_model(model, usage),
        })
        .collect();
    let now = chrono::Local::now();
    Ok(UsageModelHoursResult {
        today: now.date_naive().to_string(),
        current_hour: now.hour(),
        hours,
    })
}

fn response_usage(usage: &TokenUsageRollup) -> DashboardTokenUsageResult {
    DashboardTokenUsageResult {
        input_tokens: usage.input_tokens,
        cached_input_tokens: usage.cached_input_tokens,
        output_tokens: usage.output_tokens,
        reasoning_output_tokens: usage.reasoning_output_tokens,
        total_tokens: usage.total_tokens,
        estimated_cost_usd: usage.estimated_cost_usd,
        request_count: usage.request_count,
        success_count: usage.success_count,
        error_count: usage.error_count,
    }
}
