//! Command line: `serve`, `ask`, `start`, `stop`, `restart`, `status`, `stats`, `report`,
//! `label`, `calibrate`, `route`, `setup` and `init`, nothing else.

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "slm-router",
    version,
    about = "OpenAI-compatible router over a ladder of local and cloud tiers"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the proxy.
    Serve {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// Overrides `server.bind`.
        #[arg(long)]
        bind: Option<String>,
        /// Send one tiny request to the local model at startup so the first real one is not a cold load.
        #[arg(long)]
        warmup: bool,
    },
    /// Ask the running router one question; prints the answer, then which tier answered and why.
    Ask {
        /// The question. Text piped in on stdin is added after it, or is the question when this
        /// is left out.
        text: Option<String>,
        /// `auto`, `local`, `cloud` or a tier name.
        #[arg(long, default_value = "auto")]
        model: String,
        /// Sent as `X-Session-Id`, so follow-up questions stay on one tier.
        #[arg(long)]
        session: Option<String>,
        /// The router, e.g. `http://127.0.0.1:8080`. Default: the config's `server.bind`.
        #[arg(long)]
        url: Option<String>,
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
    },
    /// Run the router in the background, so no window has to stay open.
    Start {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// Also start it every time you log in.
        #[arg(long)]
        at_login: bool,
    },
    /// Stop the router `start` launched.
    Stop {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// Also stop starting it at login.
        #[arg(long)]
        at_login: bool,
    },
    /// Stop the router `start` launched and start it again, e.g. after editing the config.
    Restart {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
    },
    /// Say whether the router is running.
    Status {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
    },
    /// Summarise the request log.
    Stats {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// Only include requests newer than this, e.g. `24h`.
        #[arg(long)]
        since: Option<String>,
        /// Live full-screen view, refreshed every SECS seconds (default 2); q, Esc or Ctrl+C closes
        /// it. Piped output is plain text.
        #[arg(long, value_name = "SECS", num_args = 0..=1, default_missing_value = "2")]
        watch: Option<u64>,
    },
    /// Summarise the request log as Markdown, or JSON with `--json`.
    Report {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// Only include requests newer than this, e.g. `24h`.
        #[arg(long)]
        since: Option<String>,
        /// Print the summary as JSON instead of Markdown.
        #[arg(long)]
        json: bool,
    },
    /// Suggest a Rule 5 `classifier_threshold` from your own labelled prompts.
    Calibrate {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// JSONL, one `{"prompt": "...", "label": "local" | "cloud"}` per line. Default: the
        /// `slm-router.labels.jsonl` beside the config, which `slm-router label` writes.
        #[arg(long)]
        labels: Option<String>,
        /// Instead of best F1: catch the most cloud prompts while keeping at least this share
        /// of local prompts local, e.g. 0.95.
        #[arg(long, value_parser = crate::calibrate::fraction, conflicts_with = "max_false_local")]
        min_local_recall: Option<f64>,
        /// Instead of best F1: keep the most local prompts local while wrongly keeping at most
        /// this share of cloud prompts local, e.g. 0.05.
        #[arg(long, value_parser = crate::calibrate::fraction)]
        max_false_local: Option<f64>,
    },
    /// Mark a saved prompt (`log.prompts_path`) as one for the local model or the cloud, for
    /// `calibrate`. `cloud` means the local answer was not good enough.
    Label {
        #[arg(value_parser = ["local", "cloud"])]
        label: String,
        /// The request id to label. Default: the newest saved prompt.
        #[arg(long)]
        id: Option<String>,
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
    },
    /// Print the routing decision and its time for each prompt, offline; no upstream is called.
    /// Hidden: a benchmarking aid for `scripts/eval.py --bench`, outside the stable CLI.
    #[command(hide = true)]
    Route {
        /// Default: ./slm-router.toml, else the one `slm-router setup` wrote.
        #[arg(long, env = "ROUTER_CONFIG")]
        config: Option<String>,
        /// JSONL, one `{"prompt": "..."}` per line; other fields are ignored.
        #[arg(long)]
        prompts: String,
    },
    /// Pick and measure your local model, then write a working config. Asks before replacing one.
    Setup {
        /// Where to write the config. Default: the user config dir, where every command finds it.
        #[arg(long)]
        path: Option<String>,
        /// Replace an existing config without asking.
        #[arg(long)]
        force: bool,
        /// The address to serve on, such as 127.0.0.1:8090. Default: the current config's, else
        /// the first free port from 8080.
        #[arg(long)]
        bind: Option<String>,
    },
    /// Write the documented example config to start from.
    Init {
        #[arg(long, default_value = "slm-router.toml")]
        path: String,
        /// Overwrite an existing file.
        #[arg(long)]
        force: bool,
    },
}
