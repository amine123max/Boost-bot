use boost_core::storage::Storage;

pub(crate) fn normalize_reasoning_effort(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some("none"),
        "minimal" => Some("minimal"),
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "extra_high" => Some("xhigh"),
        "max" => Some("max"),
        "ultra" => Some("ultra"),
        _ => None,
    }
}

pub(crate) fn key_reasoning_effort(
    storage: &Storage,
    model: Option<&str>,
    value: Option<&str>,
) -> Result<Option<&'static str>, String> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let effort = normalize_reasoning_effort(value).ok_or("未知推理等级")?;
    if let Some(slug) = model.map(str::trim).filter(|s| !s.is_empty()) {
        let (levels, _) = storage
            .model_reasoning_options("default", slug)
            .map_err(|err| err.to_string())?;
        if !levels.is_empty()
            && !levels
                .iter()
                .any(|s| normalize_reasoning_effort(s) == Some(effort))
        {
            return Err(format!("模型 {slug} 不支持推理等级 {effort}"));
        }
    }
    Ok(Some(effort))
}

// Codex treats Ultra as a picker alias. Resolve it only for the Codex backend.
pub(crate) fn codex_ultra_effort(storage: &Storage, slug: &str) -> Result<&'static str, String> {
    let (levels, preferred) = storage
        .model_reasoning_options("default", slug)
        .map_err(|err| err.to_string())?;
    let supported: Vec<_> = levels
        .iter()
        .filter_map(|level| normalize_reasoning_effort(level))
        .filter(|level| *level != "ultra")
        .collect();
    Ok(preferred
        .as_deref()
        .and_then(normalize_reasoning_effort)
        .filter(|level| supported.contains(level))
        .or_else(|| supported.contains(&"max").then_some("max"))
        .or_else(|| supported.last().copied())
        .unwrap_or("medium"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use boost_core::rpc::types::ModelsResponse;
    use serde_json::json;

    #[test]
    fn key_presets_round_trip_and_codex_ultra_uses_model_metadata() {
        let storage = Storage::open_in_memory().unwrap();
        storage.init().unwrap();
        let models: ModelsResponse = serde_json::from_value(json!({"models": [
            {"slug":"sol","display_name":"Sol","multi_agent_reasoning_effort":"xhigh",
             "supported_reasoning_levels":[{"effort":"xhigh","description":""},
                {"effort":"max","description":""},{"effort":"ultra","description":""}]},
            {"slug":"luna","display_name":"Luna","supported_reasoning_levels":[
                {"effort":"max","description":""}]},
            {"slug":"fallback","display_name":"Fallback","multi_agent_reasoning_effort":"max",
             "supported_reasoning_levels":[{"effort":"low","description":""},
                {"effort":"high","description":""},{"effort":"ultra","description":""}]}
        ]}))
        .unwrap();
        crate::apikey_models::save_model_options_with_storage(&storage, &models).unwrap();
        for (raw, expected) in [
            ("none", "none"),
            ("minimal", "minimal"),
            ("extra_high", "xhigh"),
            (" MAX ", "max"),
            ("Ultra", "ultra"),
        ] {
            assert_eq!(
                key_reasoning_effort(&storage, None, Some(raw)).unwrap(),
                Some(expected)
            );
        }
        assert_eq!(
            key_reasoning_effort(&storage, Some("sol"), Some("ULTRA")).unwrap(),
            Some("ultra")
        );
        assert!(key_reasoning_effort(&storage, Some("luna"), Some("ultra")).is_err());
        assert_eq!(codex_ultra_effort(&storage, "sol").unwrap(), "xhigh");
        assert_eq!(codex_ultra_effort(&storage, "luna").unwrap(), "max");
        assert_eq!(codex_ultra_effort(&storage, "fallback").unwrap(), "high");
        assert_eq!(codex_ultra_effort(&storage, "unknown").unwrap(), "medium");
        assert_eq!(
            key_reasoning_effort(&storage, Some("sol"), Some(" ")).unwrap(),
            None
        );
        assert!(key_reasoning_effort(&storage, None, Some("invalid")).is_err());
    }
}
