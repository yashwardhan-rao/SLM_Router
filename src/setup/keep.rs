//! What setup carries over from the config it replaces.

use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// The cloud tiers of the old config, every setting included.
pub struct Kept {
    /// Their models, to name them in the menu.
    pub models: String,
    /// Their `[[tier]]` entries.
    pub tiers: String,
}

/// None without a `[[tier]]` in the cloud, also for the older `[cloud]` form, which setup cannot
/// put beside the tier it writes; the backup still has it.
pub fn cloud_tiers(config: &Path) -> Option<Kept> {
    let mut old: Table = std::fs::read_to_string(config).ok()?.parse().ok()?;
    let Value::Array(mut tiers) = old.remove("tier")? else {
        return None;
    };
    tiers.retain(|t| t.get("local").and_then(Value::as_bool) != Some(true));
    let models: Vec<&str> = (tiers.iter())
        .filter_map(|t| t.get("model")?.as_str())
        .collect();
    let models = models.join(", ");
    if models.is_empty() {
        return None;
    }
    let tiers = Table::from_iter([("tier".to_string(), Value::Array(tiers))]);
    Some(Kept {
        models,
        tiers: toml::to_string(&tiers).ok()?,
    })
}

/// Copy the config about to be replaced to `<its name>.bak`; None when there is none.
pub fn back_up(config: &Path) -> Result<Option<PathBuf>, String> {
    if !config.exists() {
        return Ok(None);
    }
    let mut bak = config.as_os_str().to_owned();
    bak.push(".bak");
    std::fs::copy(config, &bak)
        .map_err(|e| format!("cannot save the old config as {}: {e}", bak.display()))?;
    Ok(Some(bak.into()))
}
