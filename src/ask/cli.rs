//! The `ask` command: find the router (or start one for this question), then ask it.

use crate::config::{Config, locate};

/// Ask through the router at `url`, else the one the config names, else one started in process.
pub async fn run(
    text: Option<String>,
    model: &str,
    session: Option<&str>,
    url: Option<String>,
    config: Option<&str>,
) -> Result<(), String> {
    let text = super::read_question(text)?;
    // From the config, the key is found the way `serve` finds it: environment, then `.env`.
    let (url, key) = match url {
        Some(u) => (u, std::env::var("ROUTER_API_KEY").ok()),
        None => {
            let path = locate::find(config)?;
            let toml = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let cfg = Config::from_toml(&toml)?;
            let key = crate::dotenv::lookup(&path)?("ROUTER_API_KEY");
            let url = match super::reachable(&cfg.server.bind) {
                true => super::url_from_bind(&cfg.server.bind),
                false => {
                    eprintln!("slm-router: {}", super::NO_ROUTER);
                    crate::serve::in_process(&path).await?
                }
            };
            (url, key)
        }
    };
    let key = key.filter(|k| !k.is_empty());
    let mut out = std::io::stdout();
    super::ask(&url, key.as_deref(), &text, model, session, &mut out).await
}
