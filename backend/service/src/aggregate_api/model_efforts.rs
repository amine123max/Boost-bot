use super::{extract_model_ids, model_id_from_value};
use crate::reasoning_effort::normalize_reasoning_effort;
use boost_core::rpc::types::{ModelInfo, ModelReasoningLevel};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct DiscoveredModels {
    pub(crate) ids: Vec<String>,
    efforts: HashMap<String, ModelEfforts>,
}

#[derive(Default)]
struct ModelEfforts {
    levels: Vec<ModelReasoningLevel>,
    default: Option<String>,
    multi_agent: Option<String>,
}

impl From<Vec<String>> for DiscoveredModels {
    fn from(ids: Vec<String>) -> Self {
        Self {
            ids,
            ..Self::default()
        }
    }
}

impl DiscoveredModels {
    pub(crate) fn parse(body: &str) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            return Self::default();
        };
        let mut result = Self::from(extract_model_ids(&value));
        let allowed: HashSet<_> = result.ids.iter().map(String::as_str).collect();
        // Some gateways return both an access-filtered data[] and richer models[].
        // Only use presets for listed IDs. Never import an aggregator's instructions or tools.
        for list in [&value, &value["data"], &value["models"]] {
            for item in list.as_array().into_iter().flatten() {
                let Some(id) = model_id_from_value(item) else {
                    continue;
                };
                if allowed.contains(id.as_str()) {
                    if let Some(efforts) = ModelEfforts::parse(item) {
                        result.efforts.insert(id, efforts);
                    }
                }
            }
        }
        result
    }

    pub(crate) fn apply_efforts(&self, model: &mut ModelInfo) -> bool {
        let Some(presets) = self.efforts.get(&model.slug) else {
            return false;
        };
        model.supported_reasoning_levels.clone_from(&presets.levels);
        model.default_reasoning_level.clone_from(&presets.default);
        let key = "multi_agent_reasoning_effort";
        if let Some(preferred) = &presets.multi_agent {
            model
                .extra
                .insert(key.into(), Value::String(preferred.clone()));
        } else {
            model.extra.remove(key);
        }
        true
    }
}

impl ModelEfforts {
    fn parse(item: &Value) -> Option<Self> {
        let levels = item
            .get("supported_reasoning_levels")
            .or_else(|| item.get("supportedReasoningLevels"))
            .or_else(|| item.get("supported_reasoning_efforts"))
            .or_else(|| item.get("supportedReasoningEfforts"))?
            .as_array()?;
        let mut result = Self::default();
        let mut seen = HashSet::new();
        for level in levels {
            let Some(effort) = level
                .as_str()
                .or_else(|| level["effort"].as_str())
                .or_else(|| level["reasoningEffort"].as_str())
                .and_then(|value| match value.trim() {
                    "persistent" => Some("persistent"),
                    other => normalize_reasoning_effort(other),
                })
            else {
                continue;
            };
            if seen.insert(effort) {
                result.levels.push(ModelReasoningLevel {
                    effort: effort.into(),
                    description: level["description"].as_str().unwrap_or_default().to_owned(),
                    ..Default::default()
                });
            }
        }
        if seen.is_empty() {
            return None;
        }
        let supported = |key: &str| {
            item[key]
                .as_str()
                .and_then(normalize_reasoning_effort)
                .filter(|effort| seen.contains(effort))
                .map(str::to_owned)
        };
        result.default = supported("default_reasoning_level")
            .or_else(|| supported("defaultReasoningLevel"))
            .or_else(|| supported("defaultReasoningEffort"));
        result.multi_agent = supported("multi_agent_reasoning_effort")
            .or_else(|| supported("multiAgentReasoningEffort"));
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatible_metadata_only_enriches_ids_in_data() {
        let found = DiscoveredModels::parse(
            r#"{
            "data":[{"id":"model"}],
            "models":[{"slug":"private","supported_reasoning_levels":["max"]},
              {"slug":"model","supported_reasoning_levels":["extra_high","MAX","max",{"effort":"Ultra","description":"Delegate"}],
               "multi_agent_reasoning_effort":"xhigh","default_reasoning_level":"low",
               "shell_type":"disabled","base_instructions":"do not import"}]
        }"#,
        );
        assert_eq!(found.ids, ["model"]);
        assert_eq!(found.efforts.len(), 1);
        let mut model = ModelInfo {
            slug: "model".into(),
            ..Default::default()
        };
        assert!(found.apply_efforts(&mut model));
        assert_eq!(
            model
                .supported_reasoning_levels
                .iter()
                .map(|l| l.effort.as_str())
                .collect::<Vec<_>>(),
            ["xhigh", "max", "ultra"]
        );
        assert_eq!(model.extra["multi_agent_reasoning_effort"], "xhigh");
        assert_eq!(model.supported_reasoning_levels[2].description, "Delegate");
        assert!(model.default_reasoning_level.is_none());
        assert!(model.shell_type.is_none());
        assert!(model.base_instructions.is_none());
    }
}
