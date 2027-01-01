//! The cloud key: read it, check it with the provider, and save it in the `.env` beside the
//! config.

use super::{
    ask,
    cloud::{Choice, Cloud},
    yes,
};
use serde_json::Value;
use std::io::{BufRead, Write};
use std::path::Path;

/// Read a key and check it with the provider. None goes back to the menu. With `hide`, the key
/// is read from the terminal without echo; scripted input is read as it comes.
pub async fn read(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    c: &reqwest::Client,
    cloud: &Cloud,
    hide: bool,
) -> Result<Option<String>, String> {
    loop {
        let q = format!(
            "Paste your {} API key (Enter alone goes back): ",
            cloud.label
        );
        let key = match hide {
            true => hidden(out, &q)?,
            false => ask(inp, out, &q)?.unwrap_or_default(),
        };
        let key = key.trim_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
        if key.is_empty() {
            return Ok(None);
        }
        if hide {
            // Nothing was shown, so confirm the paste arrived without showing it.
            say!(out, "Got a key of {} characters.", key.chars().count());
        }
        let r = c
            .get(format!("{}/models", cloud.base_url))
            .bearer_auth(key)
            .send()
            .await;
        let problem = match r {
            Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
                say!(
                    out,
                    "The provider rejected that key (HTTP {}). Try again.",
                    r.status().as_u16()
                );
                continue;
            }
            Ok(r) if r.status().is_success() => {
                let v: Value = r.json().await.unwrap_or(Value::Null);
                let ids = v["data"].as_array().cloned().unwrap_or_default();
                if !ids.iter().any(|m| m["id"] == cloud.model.as_str()) {
                    say!(
                        out,
                        "Note: {} is not in the provider's model list, so requests to it may fail.",
                        cloud.model
                    );
                }
                say!(out, "The key works.");
                return Ok(Some(key.to_string()));
            }
            Ok(r) => format!(
                "GET {}/models answered HTTP {}",
                cloud.base_url,
                r.status().as_u16()
            ),
            Err(e) => e.to_string(),
        };
        say!(out, "Could not check the key: {problem}.");
        if yes(ask(inp, out, "Save it anyway? [y/N] ")?) {
            return Ok(Some(key.to_string()));
        }
    }
}

/// One line from the terminal, not echoed. Empty when the input has ended.
fn hidden(out: &mut impl Write, q: &str) -> Result<String, String> {
    let _ = write!(out, "{q}").and_then(|()| out.flush());
    match rpassword::read_password() {
        Ok(k) => Ok(k),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(String::new()),
        Err(e) => Err(format!("cannot read the key: {e}")),
    }
}

/// Save the key in the `.env` beside `config`, before the config that names it is written, and
/// say where hard questions go.
pub fn save(out: &mut impl Write, config: &Path, choice: &Choice) -> Result<(), String> {
    match choice {
        Choice::New(c) => {
            crate::dotenv::set(config, &c.key_env, &c.key)?;
            let env = crate::dotenv::path(config);
            say!(
                out,
                "Hard questions go to {} ({}). Its key is in {}.",
                c.label,
                c.model,
                env.display()
            );
        }
        Choice::Keep => say!(out, "Hard questions go to the cloud as before."),
        Choice::Local => say!(
            out,
            "Everything stays on this machine. /v1/responses requests that need stored state \
             (store, previous_response_id) get a 400 stateful_requires_cloud."
        ),
    }
    Ok(())
}
