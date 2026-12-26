-- Store sparse local-hour buckets for key-scoped daily and hourly model charts. As in 074,
-- retention must not subtract usage and undated lifetime rollups cannot be dated.
CREATE TABLE usage_model_hours (
    day TEXT NOT NULL,
    hour INTEGER NOT NULL CHECK(hour BETWEEN 0 AND 23),
    key_id TEXT NOT NULL,
    model TEXT NOT NULL,
    request_count INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    cached_input_tokens INTEGER NOT NULL DEFAULT 0,
    total_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost_usd REAL NOT NULL DEFAULT 0,
    PRIMARY KEY(day,model,hour,key_id)
) WITHOUT ROWID;

-- Only mismatched legacy rows need the original event dimensions when
-- request log retention is shorter than token-stat retention.
CREATE TABLE usage_model_retained_dimensions (
    stat_id INTEGER PRIMARY KEY,
    created_at INTEGER NOT NULL,
    key_id TEXT,
    model TEXT
);
CREATE TRIGGER usage_model_retain_dimensions BEFORE DELETE ON request_logs BEGIN
    INSERT INTO usage_model_retained_dimensions(stat_id,created_at,key_id,model)
    SELECT id,OLD.created_at,OLD.key_id,OLD.model FROM request_token_stats
    WHERE request_log_id=OLD.id AND (
        OLD.model IS NOT model OR OLD.key_id IS NOT key_id OR OLD.created_at<>created_at
    );
END;
CREATE TRIGGER usage_model_release_dimensions AFTER DELETE ON request_token_stats BEGIN
    DELETE FROM usage_model_retained_dimensions WHERE stat_id=OLD.id;
END;

-- Every key request is counted, including failures. An empty model is a
-- distinct, unassigned bucket, never a guess at the caller's chosen model.
INSERT INTO usage_model_hours(day,hour,key_id,model,request_count)
SELECT date(r.created_at,'unixepoch','localtime'),
       CAST(strftime('%H',r.created_at,'unixepoch','localtime') AS INTEGER),
       TRIM(r.key_id),COALESCE(NULLIF(TRIM(r.model),''),TRIM(t.model),''),COUNT(*)
FROM request_logs r LEFT JOIN request_token_stats t ON t.request_log_id=r.id
WHERE TRIM(r.key_id)<>'' GROUP BY 1,2,3,4;

CREATE TRIGGER usage_model_request_insert AFTER INSERT ON request_logs
WHEN TRIM(NEW.key_id)<>'' BEGIN
    INSERT INTO usage_model_hours(day,hour,key_id,model,request_count)
    VALUES(date(NEW.created_at,'unixepoch','localtime'),
           CAST(strftime('%H',NEW.created_at,'unixepoch','localtime') AS INTEGER),
           TRIM(NEW.key_id),IFNULL(TRIM(NEW.model),''),1)
    ON CONFLICT(day,model,hour,key_id) DO UPDATE SET request_count=request_count+1;
END;

-- Normalize inserts, upgrades and repricing identically. A stat supplies the
-- request count only if the corresponding log did not already supply it.
CREATE VIEW usage_model_token_events AS
SELECT t.id AS stat_id,
       date(COALESCE(r.created_at,d.created_at,t.created_at),'unixepoch','localtime') AS day,
       CAST(strftime('%H',COALESCE(r.created_at,d.created_at,t.created_at),'unixepoch','localtime') AS INTEGER) AS hour,
       COALESCE(NULLIF(TRIM(COALESCE(r.key_id,d.key_id)),''),TRIM(t.key_id),'') AS key_id,
       COALESCE(NULLIF(TRIM(COALESCE(r.model,d.model)),''),TRIM(t.model),'') AS model,
       CASE WHEN r.id IS NULL THEN 1 ELSE 0 END AS request_count,
       CASE WHEN TRIM(r.key_id)<>'' AND IFNULL(TRIM(r.model),'')='' AND TRIM(t.model)<>''
            THEN 1 ELSE 0 END AS assign_request,
       MAX(IFNULL(t.input_tokens,0),0) AS input_tokens,
       MIN(MAX(IFNULL(t.cached_input_tokens,0),0),MAX(IFNULL(t.input_tokens,0),0)) AS cached_input_tokens,
       MAX(IFNULL(t.output_tokens,0),0) AS output_tokens,
       MAX(IFNULL(t.reasoning_output_tokens,0),0) AS reasoning_output_tokens,
       MAX(COALESCE(t.total_tokens,IFNULL(t.input_tokens,0)+IFNULL(t.output_tokens,0)),0) AS total_tokens,
       MAX(IFNULL(t.estimated_cost_usd,0),0) AS estimated_cost_usd
FROM request_token_stats t LEFT JOIN request_logs r ON r.id=t.request_log_id
LEFT JOIN usage_model_retained_dimensions d ON d.stat_id=t.id;

INSERT INTO usage_model_hours(day,hour,key_id,model,request_count,input_tokens,cached_input_tokens,total_tokens,estimated_cost_usd)
SELECT day,hour,key_id,model,SUM(request_count),SUM(input_tokens),SUM(cached_input_tokens),SUM(total_tokens),SUM(estimated_cost_usd)
FROM usage_model_token_events WHERE key_id<>'' GROUP BY 1,2,3,4
ON CONFLICT(day,model,hour,key_id) DO UPDATE SET
    request_count=request_count+excluded.request_count,
    input_tokens=excluded.input_tokens,
    cached_input_tokens=excluded.cached_input_tokens,
    total_tokens=excluded.total_tokens,
    estimated_cost_usd=excluded.estimated_cost_usd;

CREATE TRIGGER usage_model_token_insert AFTER INSERT ON request_token_stats BEGIN
    -- A stat can supply the model omitted by its log. Move just that count.
    UPDATE usage_model_hours SET request_count=request_count-1
    WHERE (day,model,hour,key_id) = (
        SELECT day,'',hour,key_id FROM usage_model_token_events
        WHERE stat_id=NEW.id AND assign_request=1
    );
    INSERT INTO usage_model_hours(day,hour,key_id,model,request_count,input_tokens,cached_input_tokens,total_tokens,estimated_cost_usd)
    SELECT day,hour,key_id,model,request_count+assign_request,input_tokens,cached_input_tokens,total_tokens,estimated_cost_usd
    FROM usage_model_token_events WHERE stat_id=NEW.id AND key_id<>''
    ON CONFLICT(day,model,hour,key_id) DO UPDATE SET
        request_count=request_count+excluded.request_count,
        input_tokens=input_tokens+excluded.input_tokens,
        cached_input_tokens=cached_input_tokens+excluded.cached_input_tokens,
        total_tokens=total_tokens+excluded.total_tokens,
        estimated_cost_usd=estimated_cost_usd+excluded.estimated_cost_usd;
END;

CREATE TRIGGER usage_model_token_update
AFTER UPDATE OF input_tokens,cached_input_tokens,output_tokens,total_tokens,estimated_cost_usd ON request_token_stats BEGIN
    UPDATE usage_model_hours SET
        input_tokens=usage_model_hours.input_tokens+e.input_tokens-MAX(IFNULL(OLD.input_tokens,0),0),
        cached_input_tokens=usage_model_hours.cached_input_tokens+e.cached_input_tokens-MIN(MAX(IFNULL(OLD.cached_input_tokens,0),0),MAX(IFNULL(OLD.input_tokens,0),0)),
        total_tokens=usage_model_hours.total_tokens+e.total_tokens-MAX(COALESCE(OLD.total_tokens,IFNULL(OLD.input_tokens,0)+IFNULL(OLD.output_tokens,0)),0),
        estimated_cost_usd=usage_model_hours.estimated_cost_usd+e.estimated_cost_usd-MAX(IFNULL(OLD.estimated_cost_usd,0),0)
    -- Materialize the event first so repricing seeks a single composite primary key.
    FROM (SELECT * FROM usage_model_token_events WHERE stat_id=NEW.id LIMIT 1) AS e
    WHERE usage_model_hours.day=e.day AND usage_model_hours.hour=e.hour
      AND usage_model_hours.key_id=e.key_id AND usage_model_hours.model=e.model;
END;

-- Both time scales use the same retained dimensions when a stat outlives
-- its log. Subtract before the update so even a corrected key/date moves
-- the contribution from its original day without changing request counts.
DROP TRIGGER usage_daily_token_update;
CREATE TRIGGER usage_daily_token_subtract
BEFORE UPDATE OF input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens,estimated_cost_usd ON request_token_stats BEGIN
    UPDATE usage_daily_rollups SET
        input_tokens=usage_daily_rollups.input_tokens-e.input_tokens,
        cached_input_tokens=usage_daily_rollups.cached_input_tokens-e.cached_input_tokens,
        output_tokens=usage_daily_rollups.output_tokens-e.output_tokens,
        reasoning_output_tokens=usage_daily_rollups.reasoning_output_tokens-e.reasoning_output_tokens,
        total_tokens=usage_daily_rollups.total_tokens-e.total_tokens,
        estimated_cost_usd=usage_daily_rollups.estimated_cost_usd-e.estimated_cost_usd
    FROM (SELECT * FROM usage_model_token_events WHERE stat_id=OLD.id LIMIT 1) AS e
    WHERE usage_daily_rollups.day=e.day AND usage_daily_rollups.key_id=e.key_id;
END;

CREATE TRIGGER usage_daily_token_update
AFTER UPDATE OF input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens,estimated_cost_usd ON request_token_stats BEGIN
    INSERT INTO usage_daily_rollups(day,key_id,input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens,estimated_cost_usd)
    SELECT day,key_id,input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens,estimated_cost_usd
    FROM usage_model_token_events WHERE stat_id=NEW.id
    ON CONFLICT(day,key_id) DO UPDATE SET
        input_tokens=input_tokens+excluded.input_tokens,
        cached_input_tokens=cached_input_tokens+excluded.cached_input_tokens,
        output_tokens=output_tokens+excluded.output_tokens,
        reasoning_output_tokens=reasoning_output_tokens+excluded.reasoning_output_tokens,
        total_tokens=total_tokens+excluded.total_tokens,
        estimated_cost_usd=estimated_cost_usd+excluded.estimated_cost_usd;
END;
