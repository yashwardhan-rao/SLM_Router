//! The `ask` command: find the router (or start one for this question), then ask it.

use super::Answered;
use crate::config::{Config, locate};
use crate::privacy::{private_text, prompt_kept};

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
    let (url, key, cfg) = match url {
        // Not guessed: http:// would send the key unencrypted to a router that has https.
        Some(u) if !u.starts_with("http://") && !u.starts_with("https://") => {
            return Err(format!(
                "--url must start with http:// or https://, not {u:?}"
            ));
        }
        Some(u) => (u, std::env::var("ROUTER_API_KEY").ok(), None),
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
            (url, key, Some(cfg))
        }
    };
    let key = key.filter(|k| !k.is_empty());
    let mut out = std::io::stdout();
    let a = super::ask(&url, key.as_deref(), &text, model, session, &mut out).await?;
    // On stderr, like the note above: `ask ... > answer.txt` keeps only the answer and route.
    if let Some(h) = cfg.and_then(|c| hint(&c, &a, &text)) {
        eprintln!("{h}");
    }
    Ok(())
}

/// After a local answer, when its prompt was saved and a cloud tier could have answered instead:
/// how to mark this answer as one the cloud should get. Only the config `ask` read says whether
/// prompts are saved, so `--url` gets no hint.
fn hint(cfg: &Config, a: &Answered, text: &str) -> Option<String> {
    let ladder = cfg.ladder();
    let local = ladder.iter().any(|t| t.local && t.name == a.tier);
    let cloud = ladder.iter().any(|t| !t.local);
    let r = &cfg.routing;
    // The router skips private and over-long prompts, and `label` finds only saved ones.
    let kept = prompt_kept(text, private_text(text, r), r);
    let id = a.id.as_deref()?;
    (cfg.log.prompts_path.is_some() && kept && local && cloud)
        .then(|| format!("Not good enough? Mark it:  slm-router label cloud --id {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_follows_only_a_local_answer_with_prompts_saved_and_a_cloud_above() {
        let toml = |prompts: &str, cloud: &str| {
            let t = |n: &str, local: bool| {
                format!(
                    "[[tier]]\nname = \"{n}\"\nbase_url = \"http://x/v1\"\nmodel = \"m\"\nlocal = {local}\n"
                )
            };
            let cloud = if cloud.is_empty() {
                String::new()
            } else {
                t(cloud, false)
            };
            let cfg = format!(
                "[log]\npath = \"l\"\n{prompts}\n{}{cloud}",
                t("small", true)
            );
            Config::from_toml(&cfg).unwrap()
        };
        let a = |tier: &str, id: Option<&str>| Answered {
            tier: tier.into(),
            id: id.map(Into::into),
        };
        let saved = "prompts_path = \"p\"";
        let both = toml(saved, "big");
        assert_eq!(
            hint(&both, &a("small", Some("1a-0")), "hi").as_deref(),
            Some("Not good enough? Mark it:  slm-router label cloud --id 1a-0")
        );
        assert_eq!(
            hint(&both, &a("big", Some("1a-0")), "hi"),
            None,
            "a cloud answer"
        );
        assert_eq!(
            hint(&both, &a("small", None), "hi"),
            None,
            "a router without ids"
        );
        assert_eq!(
            hint(&toml("", "big"), &a("small", Some("1")), "hi"),
            None,
            "not saved"
        );
        assert_eq!(
            hint(&toml(saved, ""), &a("small", Some("1")), "hi"),
            None,
            "no cloud"
        );
        // Prompts the router does not save: a secret (even when forced local), or too long.
        let secret = "key AWS_SECRET_ACCESS_KEY=abc123def456ghi789jkl012mno345pqr678stu9";
        assert_eq!(
            hint(&both, &a("small", Some("1")), secret),
            None,
            "a secret"
        );
        let long = "word ".repeat(2000);
        assert_eq!(hint(&both, &a("small", Some("1")), &long), None, "too long");
    }
}
