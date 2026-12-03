#!/bin/sh
# SLM_Router uninstaller for Linux and macOS. Paste into a terminal:
#   curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/uninstall.sh | sh
# It undoes install.sh and `start --at-login`: stops the router, removes the login file and the
# binary, then asks before deleting your settings (config, API key, logs). If you installed with
# SLM_ROUTER_INSTALL_DIR, set it here too, on the `sh` side of the pipe.
set -eu

bin=${SLM_ROUTER_INSTALL_DIR:-$HOME/.local/bin}/slm-router
# The folders the router itself uses (src/config/locate.rs, src/login.rs).
conf=${XDG_CONFIG_HOME:-$HOME/.config}
cfg=$conf/slm-router
case "$(uname -s)" in
  Darwin) login=$HOME/Library/LaunchAgents/io.github.yashwardhan-rao.slm-router.plist ;;
  *) login=$conf/autostart/slm-router.desktop ;;
esac

# Name the config, because `stop` looks in ./ first. 1.1.0 has no `stop`: hide its usage error.
if [ -x "$bin" ] && [ -f "$cfg/slm-router.toml" ]; then
  "$bin" stop --config "$cfg/slm-router.toml" 2>/dev/null || true
fi
if [ -f "$login" ]; then rm -f "$login"; echo "Removed $login, so it no longer starts at login."; fi
# Only the file: the folder is shared, and install.sh never edited PATH.
if [ -e "$bin" ]; then rm -f "$bin"; echo "Removed $bin."; fi
# Unlike on Windows, a running router does not block the removal, so only point it out.
# Checked twice: `stop` returns once the port closes, and the process may take a moment to exit.
if pgrep -x slm-router >/dev/null 2>&1 && sleep 1 && pgrep -x slm-router >/dev/null 2>&1; then
  echo "An slm-router is still running, e.g. in another window. Stop it there with Ctrl+C, or run: pkill -x slm-router"
fi

if [ -d "$cfg" ]; then
  answer=
  # `curl | sh` gives the script no keyboard, so ask on the terminal; with none, keep them.
  if [ -t 1 ] && (exec </dev/tty) 2>/dev/null; then
    printf 'Also delete your settings in %s (config, API key, logs)? [y/N] ' "$cfg"
    read -r answer </dev/tty || answer=
  fi
  case $answer in
    [yY]*) rm -rf "$cfg"; echo "Removed $cfg." ;;
    *) echo "Kept your settings in $cfg." ;;
  esac
fi
echo "slm-router is uninstalled."
