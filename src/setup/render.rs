//! The config `setup` writes: choices and measurements in, TOML text out. No I/O.

use super::{cloud::Cloud, measure::Measured, ollama::Model};
use std::path::Path;
use std::time::Duration;

/// Ollama sends a non-streamed reply's headers only when the answer is done, so the first-byte
/// timeout must cover a cold load plus the longest answer, one that fills the whole context.
/// The load is doubled because the measured one may have read the model from the OS file cache.
pub fn first_byte_ms(load: Duration, context: u64, tok_s: f64) -> u64 {
    let ms = 2000.0 * load.as_secs_f64() + 1000.0 * context as f64 / tok_s.max(0.1);
    (ms / 5000.0).ceil() as u64 * 5000
}

/// The first-byte timeout to write: never below the router's 15 s default.
fn timeout_ms(m: &Measured) -> u64 {
    first_byte_ms(m.load, m.context, m.tok_s).max(15_000)
}

pub fn summary(m: &Measured) -> String {
    let gpu = match m.gpu_share {
        s if s >= 0.999 => "all of it in GPU memory".to_string(),
        s if s <= 0.001 => "no GPU in use".to_string(),
        s => format!("{:.0}% in GPU memory and the rest on the CPU", s * 100.0),
    };
    format!(
        "loads in {:.1} s, {gpu}, {:.0} tokens/s",
        m.load.as_secs_f64(),
        m.tok_s
    )
}

/// The longest a non-streamed answer may take before the router gives up on it.
pub fn longest_answer(m: &Measured) -> String {
    format!("{} s", timeout_ms(m) / 1000)
}

fn quote(s: &str) -> String {
    toml::Value::String(s.into()).to_string()
}

/// The config for `model`, served by the Ollama at `ollama`: one local tier, plus the cloud tier
/// when there is one.
pub fn render(
    ollama: &str,
    model: &Model,
    m: &Measured,
    cloud: Option<&Cloud>,
    bind: &str,
    log: &Path,
    save_prompts: bool,
) -> String {
    // Both written out: an unset supports_vision would copy supports_tools.
    let (tools, vision) = (model.can("tools"), model.can("vision"));
    // Measured on Ollama 0.40: "Say hi in 3 words" took 29 s with thinking and 0.2 s without.
    let think = match model.can("thinking") {
        true => {
            "# It thinks before answering; \"none\" turns that off for quick replies. \
                 Delete the line to keep it on.\nreasoning_effort = \"none\"\n"
        }
        false => "",
    };
    let fb = timeout_ms(m);
    // Alone, the local tier takes everything; with a cloud above it, longer prompts move up.
    let (ctx_limit, above) = match cloud {
        None => (String::new(), String::new()),
        Some(c) => (
            format!("max_context_tokens = {}\n", m.context),
            format!(
                "\n# Hard questions, and prompts too long for the local model, go here.\n\
                 # Its key is in the .env file next to this one.\n\
                 [[tier]]\nname = \"cloud\"\nbase_url = {}\nmodel = {}\napi_key_env = {}\n{}",
                quote(&c.base_url),
                quote(&c.model),
                quote(&c.key_env),
                c.extra
            ),
        ),
    };
    let text = format!(
        r##"# Written by `slm-router setup`. Run it again to pick another model.
# Every option is explained in the example config: slm-router init --path example.toml
version = 1

[server]
bind = {bind}

[log]
path = {log}
{save}prompts_path = {prompts}

# Measured by setup: {summary}.
# The timeouts cover a cold load plus an answer that fills the model's {ctx}-token context.
[[tier]]
name = "local"
base_url = {base}
model = {model}
local = true
supports_tools = {tools}
supports_vision = {vision}
first_byte_timeout_ms = {fb}
read_timeout_ms = {rt}
{think}{ctx_limit}"##,
        bind = quote(bind),
        log = quote(&log.display().to_string()),
        save = match save_prompts {
            true =>
                "# Your prompts are saved here, so `slm-router label` can mark bad local answers:\n",
            false =>
                "# Uncomment to save your prompts, so `slm-router label` can mark bad local answers:\n# ",
        },
        prompts = quote(
            &log.with_file_name("slm-router.prompts.jsonl")
                .display()
                .to_string()
        ),
        summary = summary(m),
        ctx = m.context,
        base = quote(&format!("{ollama}/v1")),
        model = quote(&model.name),
        rt = fb.max(120_000),
    );
    text + &above
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
