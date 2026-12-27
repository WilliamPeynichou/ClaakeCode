//! The models we advise: `local-models.json`, read on GitHub so that a new one needs no new version
//! of Claake. It is not part of `models.json`: an installed version refuses that whole file when it
//! meets a provider it does not know.

use serde::{Deserialize, Serialize};

const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// Its name on Hugging Face, for the engine of Claake.
    pub name: String,
    pub label: String,
    pub download_bytes: u64,
    /// Memory it takes with a conversation long enough for its uses.
    pub memory_bytes: u64,
    pub uses: Vec<Use>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Use {
    Questions,
    Documents,
    Code,
}

#[derive(Deserialize)]
struct File {
    format: u32,
    models: Vec<Suggestion>,
}

pub fn parse(json: &str) -> Result<Vec<Suggestion>, String> {
    let file: File = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if file.format > FORMAT {
        return Err(format!("unsupported format {}", file.format));
    }
    match file.models.iter().find(|model| model.name.trim().is_empty() || model.label.trim().is_empty() || model.uses.is_empty()) {
        Some(model) => Err(format!("incomplete model `{}`", model.name)),
        None => Ok(file.models),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_list_is_valid() {
        parse(include_str!("../../../local-models.json")).unwrap();
    }

    #[test]
    fn a_wrong_list_is_refused_as_a_whole() {
        let model = |name: &str, uses: &str| {
            format!(r#"{{"format":1,"models":[{{"name":"{name}","label":"M","downloadBytes":1,"memoryBytes":2,"uses":[{uses}]}}]}}"#)
        };
        assert_eq!(parse(&model("m:1b", r#""questions","code""#)).unwrap()[0].uses, [Use::Questions, Use::Code]);
        assert!(parse(&model(" ", r#""code""#)).is_err());
        assert!(parse(&model("m:1b", "")).is_err());
        assert!(parse(&model("m:1b", r#""dishes""#)).is_err());
        assert!(parse(r#"{"format":2,"models":[]}"#).is_err());
    }
}
