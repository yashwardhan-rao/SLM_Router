#!/bin/sh
# SLM_Router installer for Linux (x86_64) and macOS (Apple silicon). Paste into a terminal:
#   curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.sh | sh
# It downloads the release binary, checks its SHA-256, installs it for this user and starts
# `slm-router setup`. Optional, set on the `sh` side of the pipe:
#   SLM_ROUTER_VERSION=v1.1.0          a specific release instead of the latest
#   SLM_ROUTER_INSTALL_DIR=/some/bin   instead of ~/.local/bin
set -eu

die() { echo "slm-router install: $*" >&2; exit 1; }

releases=https://github.com/yashwardhan-rao/SLM_Router/releases
if [ -n "${SLM_ROUTER_VERSION:-}" ]; then base=$releases/download/$SLM_ROUTER_VERSION
else base=$releases/latest/download; fi
dir=${SLM_ROUTER_INSTALL_DIR:-$HOME/.local/bin}

case "$(uname -s)/$(uname -m)" in
  Linux/x86_64) asset=slm-router-linux-x86_64 ;;
  Darwin/arm64) asset=slm-router-macos-aarch64 ;;
  *) die "no prebuilt binary for $(uname -s) $(uname -m). Build it from source with Rust:
    cargo install --git https://github.com/yashwardhan-rao/SLM_Router" ;;
esac

if command -v curl >/dev/null 2>&1; then fetch() { curl -fsSL "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then fetch() { wget -qO "$2" "$1"; }
else die "needs curl or wget"; fi
if command -v sha256sum >/dev/null 2>&1; then sha() { sha256sum "$1"; }
elif command -v shasum >/dev/null 2>&1; then sha() { shasum -a 256 "$1"; }
else die "needs sha256sum or shasum"; fi

mkdir -p "$dir"
# Downloaded next to the target, so the final mv is a rename that also works while it runs.
tmp=$dir/.slm-router.download
trap 'rm -f "$tmp" "$tmp.sha256"' EXIT
echo "Downloading $asset from $base ..."
fetch "$base/$asset" "$tmp"
fetch "$base/$asset.sha256" "$tmp.sha256"
want=$(cut -d' ' -f1 <"$tmp.sha256")
got=$(sha "$tmp" | cut -d' ' -f1)
[ "$got" = "$want" ] || die "the download is damaged (SHA-256 $got, expected $want). Nothing was installed."
chmod +x "$tmp"
# Before anything is replaced: an older or musl Linux passes the checksum but cannot run it.
"$tmp" --version >/dev/null 2>&1 || die "this binary does not run on this system (its C library may be too old). Nothing was installed. Build from source with Rust:
    cargo install --git https://github.com/yashwardhan-rao/SLM_Router"
# A router started with `slm-router start` would keep running the old binary, so stop it now
# and start the new one at the end. 1.1.0 has no `stop`, so nothing restarts after it.
restart=
if [ -x "$dir/slm-router" ] && "$dir/slm-router" stop 2>/dev/null | grep -q '^Stopped the router'; then
  restart=1
fi
if ! mv -f "$tmp" "$dir/slm-router"; then
  # The old binary is still there: bring back the router stopped above.
  if [ -n "$restart" ]; then "$dir/slm-router" start || true; fi
  die "cannot replace $dir/slm-router"
fi

echo "Installed $("$dir/slm-router" --version) at $dir/slm-router"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "$dir is not on your PATH. Add this line to ~/.profile (or your shell's rc file):"
     echo "    export PATH=\"$dir:\$PATH\"" ;;
esac
# `curl | sh` gives the script no keyboard, so the wizard reads the terminal directly.
# A failed or interrupted setup must not skip the restart below (set -e would stop here).
if [ -t 1 ] && (exec </dev/tty) 2>/dev/null; then
  # Ctrl+C reaches this script too: the trap lets setup die but not the script. Not `trap ''`,
  # which setup would inherit, so Ctrl+C could not end it.
  trap ':' INT
  "$dir/slm-router" setup </dev/tty || echo "Setup did not finish; run  slm-router setup  again."
  trap - INT
else echo "Next, run:  slm-router setup"; fi
# Setup may have started it already; `start` then says so and does nothing.
if [ -n "$restart" ]; then "$dir/slm-router" start; fi
