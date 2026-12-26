use super::request_token_stats::token_usage_rollup_from_row;
use super::{Storage, TokenUsageRollup};
use rusqlite::{params, Result};
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct UsageHistory {
    pub totals: TokenUsageRollup,
    pub days: Vec<(String, TokenUsageRollup)>,
    pub models_by_day: HashMap<String, Vec<(String, TokenUsageRollup)>>,
    pub has_undated_history: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{RequestLog, RequestTokenStat};

    fn record(storage: &Storage, key: &str, at: i64, status: i64) {
        let log = RequestLog {
            key_id: Some(key.into()),
            model: Some(format!("model-{key}")),
            request_path: "/v1/responses".into(),
            method: "POST".into(),
            status_code: Some(status),
            created_at: at,
            ..Default::default()
        };
        let stat = RequestTokenStat {
            request_log_id: 0,
            key_id: Some(key.into()),
            account_id: None,
            model: Some("upstream-alias".into()),
            input_tokens: Some(1000),
            cached_input_tokens: Some(800),
            output_tokens: Some(200),
            total_tokens: Some(1200),
            reasoning_output_tokens: Some(50),
            estimated_cost_usd: Some(0.125),
            created_at: at,
        };
        storage
            .insert_request_log_with_token_stat(&log, &stat)
            .unwrap();
    }

    #[test]
    fn history_survives_retention_and_log_clearing_without_resetting_key_totals() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        record(&storage, "key-one", 1700000000, 200);
        record(&storage, "key-one", 1700086400, 500);
        storage
            .insert_request_log(&RequestLog {
                key_id: Some("key-one".into()),
                status_code: Some(503),
                created_at: 1700086401,
                ..Default::default()
            })
            .unwrap();
        let before = storage.read_usage_history(true, None).unwrap();
        assert_eq!(before.totals.request_count, 3);
        assert_eq!(before.totals.total_tokens, 2400);
        assert_eq!(before.totals.cached_input_tokens, 1600);
        assert_eq!(before.totals.estimated_cost_usd, 0.25);
        assert_eq!(before.days.len(), 2);
        assert_eq!(before.days[1].1.request_count, 2);
        assert_eq!(before.days[1].1.error_count, 2);
        storage.clear_request_logs().unwrap();
        storage.init().unwrap();
        let after = storage.read_usage_history(true, None).unwrap();
        assert_eq!(after.totals.request_count, 3);
        assert_eq!(after.totals.total_tokens, 2400);
        assert_eq!(after.totals.estimated_cost_usd, 0.25);
        assert_eq!(after.days[0].1.total_tokens, 1200);
        assert_eq!(after.days[1].1.total_tokens, 1200);
        let models = &after.models_by_day[&after.days[1].0];
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].0, "model-key-one");
        // The second request had no model. Do not assign it to an unrelated model.
        assert_eq!(models[0].1.request_count, 1);
        assert_eq!(models[0].1.total_tokens, 1200);
        assert_eq!(models[0].1.estimated_cost_usd, 0.125);
        let day = &after.days[1].0;
        let hours = storage.read_usage_model_hours(None, day, day).unwrap();
        assert_eq!(hours.len(), 2);
        assert_eq!(
            hours
                .iter()
                .find(|r| r.2.is_empty())
                .unwrap()
                .3
                .request_count,
            1
        );
        assert!(!after.has_undated_history);
        assert_eq!(
            storage.summarize_request_token_stats_by_key().unwrap()[0].total_tokens,
            2400
        );
    }

    #[test]
    fn history_respects_key_ownership_and_local_midnight() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        let midnight: i64 = storage
            .conn
            .query_row(
                "SELECT CAST(strftime('%s','2026-11-11 00:00:00','utc') AS INTEGER)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        storage.conn.execute_batch("INSERT INTO app_users(id,username,password_hash,role,status,created_at,updated_at) VALUES('alice','alice','unused-test-hash','member','active',0,0);
            INSERT INTO api_keys(id,name,key_hash,status,created_at) VALUES('key-one','one','test-hash','active',0);").unwrap();
        record(&storage, "key-one", midnight - 1, 200);
        record(&storage, "key-one", midnight, 200);
        record(&storage, "key-two", midnight, 200);
        storage.conn.execute("INSERT INTO api_key_owners(key_id,owner_kind,owner_user_id,updated_at) VALUES('key-one','user','alice',0)",[]).unwrap();
        let alice = storage.read_usage_history(true, Some("alice")).unwrap();
        assert_eq!(alice.totals.request_count, 2);
        assert_eq!(alice.totals.total_tokens, 2400);
        assert_eq!(alice.days[0].0, "2026-11-10");
        assert_eq!(alice.days[1].0, "2026-11-11");
        for (day, _) in &alice.days {
            let models = &alice.models_by_day[day];
            assert_eq!(models.len(), 1);
            assert_eq!(models[0].0, "model-key-one");
            assert_eq!(models[0].1.total_tokens, 1200);
        }
        assert!(storage
            .read_usage_history(true, Some("bob"))
            .unwrap()
            .models_by_day
            .is_empty());
        assert!(storage
            .read_usage_history(false, None)
            .unwrap()
            .models_by_day
            .is_empty());
        let hours = storage
            .read_usage_model_hours(Some("alice"), "2026-11-10", "2026-11-11")
            .unwrap();
        assert_eq!(hours.len(), 2);
        assert_eq!(hours[0].1, 23);
        assert_eq!(hours[1].1, 0);
        assert_eq!(hours[1].2, "model-key-one");
        assert_eq!(hours[1].3.total_tokens, 1200);
        assert!(storage
            .read_usage_model_hours(Some("bob"), "2026-11-10", "2026-11-11")
            .unwrap()
            .is_empty());
        let admin = storage.read_usage_history(true, None).unwrap();
        assert_eq!(admin.models_by_day["2026-11-11"].len(), 2);
        assert_eq!(
            storage
                .read_usage_history(true, Some("bob"))
                .unwrap()
                .totals
                .request_count,
            0
        );
        assert_eq!(
            storage
                .read_usage_history(true, None)
                .unwrap()
                .totals
                .request_count,
            3
        );
    }

    #[test]
    fn model_history_backfills_dated_records_once_and_tracks_repricing() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        storage
            .conn
            .execute_batch(
                "
            DROP TRIGGER usage_model_request_insert;
            DROP TRIGGER usage_model_token_insert;
            DROP TRIGGER usage_model_token_update;
            DROP TRIGGER usage_daily_token_subtract;
            DROP TRIGGER usage_model_retain_dimensions;
            DROP TRIGGER usage_model_release_dimensions;
            DROP VIEW usage_model_token_events;
            DROP TABLE usage_model_retained_dimensions;
            DROP TABLE usage_model_hours;
            DELETE FROM schema_migrations WHERE version='076_usage_model_hours';
        ",
            )
            .unwrap();
        let at = 1700000000;
        record(&storage, "one", at - 86400, 200);
        storage.clear_request_logs().unwrap();
        record(&storage, "one", at, 200);
        storage
            .insert_request_log(&RequestLog {
                key_id: Some("one".into()),
                model: Some(" model-one ".into()),
                status_code: Some(503),
                created_at: at,
                ..Default::default()
            })
            .unwrap();
        let stat = RequestTokenStat {
            key_id: Some("one".into()),
            model: Some("from-stat".into()),
            input_tokens: Some(12),
            cached_input_tokens: Some(15),
            output_tokens: Some(3),
            estimated_cost_usd: Some(-1.0),
            created_at: at,
            ..Default::default()
        };
        storage
            .insert_request_log_with_token_stat(
                &RequestLog {
                    key_id: Some("one".into()),
                    model: Some(" ".into()),
                    created_at: at,
                    ..Default::default()
                },
                &stat,
            )
            .unwrap();
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id: 9999,
                ..stat.clone()
            })
            .unwrap();
        storage.init().unwrap();
        storage.init().unwrap();
        let before = storage.read_usage_history(true, None).unwrap();
        assert_eq!(before.days.len(), 2);
        assert_eq!(before.models_by_day.len(), 1);
        let day = &before.days[1].0;
        let models = &before.models_by_day[day];
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].0, "from-stat");
        assert_eq!(models[0].1.request_count, 2);
        assert_eq!(models[0].1.input_tokens, 24);
        assert_eq!(models[0].1.cached_input_tokens, 24);
        assert_eq!(models[0].1.total_tokens, 30);
        assert_eq!(models[0].1.estimated_cost_usd, 0.0);
        assert_eq!(models[1].0, "model-one");
        assert_eq!(models[1].1.request_count, 2);
        assert_eq!(models[1].1.total_tokens, 1200);
        assert_eq!(before.days[1].1.request_count, 4);
        storage
            .insert_request_token_stat(&RequestTokenStat {
                request_log_id: 10000,
                ..stat
            })
            .unwrap();
        storage
            .conn
            .execute(
                "UPDATE request_token_stats SET input_tokens=18, cached_input_tokens=5,
            total_tokens=21, estimated_cost_usd=0.25 WHERE model='from-stat'",
                [],
            )
            .unwrap();
        let after = storage.read_usage_history(true, None).unwrap();
        let repriced = &after.models_by_day[day][0].1;
        assert_eq!(repriced.request_count, 3);
        assert_eq!(repriced.input_tokens, 54);
        assert_eq!(repriced.cached_input_tokens, 15);
        assert_eq!(repriced.total_tokens, 63);
        assert_eq!(repriced.estimated_cost_usd, 0.75);
        assert_eq!(after.days[1].1.total_tokens, 1263);
        assert_eq!(after.days[1].1.estimated_cost_usd, 0.875);
    }

    #[test]
    fn hourly_usage_keeps_the_original_model_when_logs_expire_before_stats() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        record(&storage, "one", 1700000000, 200);
        storage
            .conn
            .execute("DELETE FROM request_logs", [])
            .unwrap();
        storage
            .conn
            .execute(
                "UPDATE request_token_stats SET estimated_cost_usd=3.125",
                [],
            )
            .unwrap();
        let history = storage.read_usage_history(true, None).unwrap();
        let day = &history.days[0].0;
        let models = &history.models_by_day[day];
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].0, "model-one");
        assert_eq!(models[0].1.estimated_cost_usd, 3.125);
        storage
            .conn
            .execute("DELETE FROM request_token_stats", [])
            .unwrap();
        assert_eq!(
            storage
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM usage_model_retained_dimensions",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }

    #[test]
    fn repricing_after_log_expiry_cannot_assign_a_delta_to_another_key_or_day() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        storage
            .insert_request_log_with_token_stat(
                &RequestLog {
                    key_id: Some("original".into()),
                    model: Some("public".into()),
                    created_at: 1700000000,
                    ..Default::default()
                },
                &RequestTokenStat {
                    key_id: Some("different".into()),
                    model: Some("alias".into()),
                    created_at: 1700086400,
                    input_tokens: Some(10),
                    cached_input_tokens: Some(2),
                    output_tokens: Some(3),
                    reasoning_output_tokens: Some(2),
                    estimated_cost_usd: Some(0.25),
                    ..Default::default()
                },
            )
            .unwrap();
        let before = storage.read_usage_history(true, None).unwrap();
        storage
            .conn
            .execute("DELETE FROM request_logs", [])
            .unwrap();
        storage.conn.execute("UPDATE request_token_stats SET estimated_cost_usd=1.75,output_tokens=6,reasoning_output_tokens=4,cached_input_tokens=7",[]).unwrap();
        let after = storage.read_usage_history(true, None).unwrap();
        assert_eq!(after.days.len(), 1);
        let (day, usage) = &after.days[0];
        assert_eq!(day, &before.days[0].0);
        assert_eq!(usage.request_count, 1);
        assert_eq!(usage.cached_input_tokens, 7);
        assert_eq!(usage.output_tokens, 6);
        assert_eq!(usage.reasoning_output_tokens, 4);
        assert_eq!(usage.total_tokens, 16);
        assert_eq!(usage.estimated_cost_usd, 1.75);
        assert_eq!(after.models_by_day[day][0].1.estimated_cost_usd, 1.75);
        assert_eq!(
            storage
                .conn
                .query_row("SELECT key_id FROM usage_daily_rollups", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "original"
        );
    }

    #[test]
    fn hourly_usage_attributes_a_missing_model_once_when_stats_arrive() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        for model in [None, Some("later")] {
            storage
                .insert_request_log_with_token_stat(
                    &RequestLog {
                        key_id: Some("one".into()),
                        created_at: 1700000000,
                        ..Default::default()
                    },
                    &RequestTokenStat {
                        key_id: Some("one".into()),
                        model: model.map(str::to_string),
                        input_tokens: Some(100),
                        total_tokens: Some(125),
                        estimated_cost_usd: Some(0.25),
                        created_at: 1700000000,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let history = storage.read_usage_history(true, None).unwrap();
        let day = &history.days[0].0;
        assert_eq!(history.days[0].1.request_count, 2);
        let hours = storage.read_usage_model_hours(None, day, day).unwrap();
        assert_eq!(hours.len(), 2);
        for (_, _, _, usage) in hours {
            assert_eq!(usage.request_count, 1);
            assert_eq!(usage.total_tokens, 125);
            assert_eq!(usage.estimated_cost_usd, 0.25);
        }
    }
    #[test]
    fn legacy_lifetime_totals_are_preserved_without_inventing_daily_history() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        for trigger in [
            "usage_daily_request_insert",
            "usage_daily_token_insert",
            "usage_daily_token_update",
            "usage_daily_token_subtract",
        ] {
            storage
                .conn
                .execute_batch(&format!("DROP TRIGGER {trigger};"))
                .unwrap();
        }
        storage
            .conn
            .execute_batch("DROP TABLE usage_daily_rollups;DROP TABLE usage_history_legacy_keys;")
            .unwrap();
        record(&storage, "legacy", 1700000000, 200);
        storage.clear_request_logs().unwrap();
        record(&storage, "legacy", 1700086400, 200);
        storage
            .conn
            .execute_batch(include_str!("../../migrations/074_usage_daily_history.sql"))
            .unwrap();
        let history = storage.read_usage_history(true, None).unwrap();
        assert_eq!(history.totals.total_tokens, 2400);
        assert_eq!(history.totals.request_count, 2);
        assert!(history.has_undated_history);
        assert_eq!(history.days.len(), 1);
        assert_eq!(history.days[0].1.total_tokens, 1200);
        storage
            .conn
            .execute("UPDATE request_token_stats SET estimated_cost_usd=0.5", [])
            .unwrap();
        let repriced = storage.read_usage_history(true, None).unwrap();
        assert_eq!(repriced.totals.estimated_cost_usd, 0.625);
        assert_eq!(repriced.days[0].1.estimated_cost_usd, 0.5);
    }
}

const FILTER: &str = "(?1=0 OR TRIM(s.key_id)<>'')
    AND (?2 IS NULL OR s.key_id IN (
        SELECT key_id FROM api_key_owners WHERE owner_kind='user' AND owner_user_id=?2
    ))";

fn model_usage(row: &rusqlite::Row<'_>) -> Result<TokenUsageRollup> {
    Ok(TokenUsageRollup {
        request_count: row.get::<_, i64>(2)?.max(0),
        input_tokens: row.get::<_, i64>(3)?.max(0),
        cached_input_tokens: row.get::<_, i64>(4)?.max(0),
        total_tokens: row.get::<_, i64>(5)?.max(0),
        estimated_cost_usd: row.get::<_, f64>(6)?.max(0.0),
        ..Default::default()
    })
}

impl Storage {
    pub fn read_usage_model_hours(
        &self,
        user_id: Option<&str>,
        start: &str,
        end: &str,
    ) -> Result<Vec<(String, u8, String, TokenUsageRollup)>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT day,model,SUM(request_count),SUM(input_tokens),SUM(cached_input_tokens),
               SUM(total_tokens),SUM(estimated_cost_usd),hour
             FROM usage_model_hours s WHERE {FILTER} AND day BETWEEN ?3 AND ?4
             GROUP BY day,model,hour
             HAVING SUM(request_count)>0 OR SUM(input_tokens)>0 OR SUM(total_tokens)>0 OR SUM(estimated_cost_usd)>0
             ORDER BY day,hour,model"
        ))?;
        let rows = statement.query_map(params![true, user_id, start, end], |row| {
            Ok((row.get(0)?, row.get(7)?, row.get(1)?, model_usage(row)?))
        })?;
        rows.collect()
    }

    pub(super) fn migrate_usage_history(&self) -> Result<()> {
        // Schema, backfill, triggers and the migration marker commit together.
        let transaction = rusqlite::Transaction::new_unchecked(
            &self.conn,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        if !self.has_migration("074_usage_daily_history")? {
            transaction
                .execute_batch(include_str!("../../migrations/074_usage_daily_history.sql"))?;
            self.mark_migration("074_usage_daily_history")?;
        }
        if !self.has_migration("076_usage_model_hours")? {
            transaction
                .execute_batch(include_str!("../../migrations/076_usage_model_hours.sql"))?;
            self.mark_migration("076_usage_model_hours")?;
        }
        transaction.commit()
    }

    /// Lifetime tokens/cost continue using the same detailed + compacted records
    /// as API-key quotas. Calendar records never replace or reset those totals.
    pub fn read_usage_history(
        &self,
        keys_only: bool,
        user_id: Option<&str>,
    ) -> Result<UsageHistory> {
        // Read the totals, calendar and model series from the same snapshot,
        // even when the gateway is settling new requests concurrently.
        let snapshot = self.conn.unchecked_transaction()?;
        let totals_sql = format!("WITH all_stats AS (
            SELECT COALESCE(key_id,'') key_id,input_tokens,cached_input_tokens,output_tokens,
                reasoning_output_tokens,total_tokens,estimated_cost_usd,1 request_count
            FROM request_token_stats
            UNION ALL
            SELECT key_id,input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,
                total_tokens,estimated_cost_usd,source_rows request_count FROM request_token_stat_rollups
        ) SELECT
            COALESCE(SUM(MAX(IFNULL(input_tokens,0),0)),0),
            COALESCE(SUM(MIN(MAX(IFNULL(cached_input_tokens,0),0),MAX(IFNULL(input_tokens,0),0))),0),
            COALESCE(SUM(MAX(IFNULL(output_tokens,0),0)),0),
            COALESCE(SUM(MAX(IFNULL(reasoning_output_tokens,0),0)),0),
            COALESCE(SUM(MAX(COALESCE(total_tokens,IFNULL(input_tokens,0)+IFNULL(output_tokens,0)),0)),0),
            COALESCE(SUM(MAX(IFNULL(estimated_cost_usd,0),0)),0),
            COALESCE(SUM(request_count),0),0,0
        FROM all_stats s WHERE {FILTER}");
        let mut totals = snapshot.query_row(&totals_sql, params![keys_only, user_id], |row| {
            token_usage_rollup_from_row(row, 0)
        })?;
        let daily_sql = format!(
            "SELECT day,SUM(input_tokens),SUM(cached_input_tokens),SUM(output_tokens),
            SUM(reasoning_output_tokens),SUM(total_tokens),SUM(estimated_cost_usd),
            SUM(request_count),SUM(success_count),SUM(error_count)
            FROM usage_daily_rollups s WHERE {FILTER} GROUP BY day ORDER BY day"
        );
        let days = snapshot
            .prepare(&daily_sql)?
            .query_map(params![keys_only, user_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    token_usage_rollup_from_row(row, 1)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let has_undated_history: bool = snapshot.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM usage_history_legacy_keys s WHERE {FILTER})"),
            params![keys_only, user_id],
            |row| row.get(0),
        )?;
        let mut models_by_day = HashMap::<String, Vec<_>>::new();
        if keys_only {
            let mut statement = snapshot.prepare(&format!(
                "SELECT day,model,SUM(request_count),SUM(input_tokens),SUM(cached_input_tokens),
                    SUM(total_tokens),SUM(estimated_cost_usd)
                 FROM usage_model_hours s WHERE {FILTER} AND model<>''
                 GROUP BY day,model ORDER BY day,model"
            ))?;
            let mut rows = statement.query(params![keys_only, user_id])?;
            while let Some(row) = rows.next()? {
                let usage = model_usage(row)?;
                models_by_day
                    .entry(row.get(0)?)
                    .or_default()
                    .push((row.get(1)?, usage));
            }
        }
        snapshot.commit()?;
        let daily_request_count: i64 = days.iter().map(|(_, usage)| usage.request_count).sum();
        totals.request_count = if has_undated_history {
            // Legacy compaction kept token-stat counts, but discarded the dates
            // and failed requests without stats. Report a confirmed lower bound.
            totals.request_count.max(daily_request_count)
        } else {
            daily_request_count
        };
        totals.success_count = days.iter().map(|(_, usage)| usage.success_count).sum();
        totals.error_count = days.iter().map(|(_, usage)| usage.error_count).sum();
        Ok(UsageHistory {
            totals,
            days,
            models_by_day,
            has_undated_history,
        })
    }
}
