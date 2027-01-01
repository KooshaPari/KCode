#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
strict=0

usage() {
  cat <<'USAGE'
Usage:
  scripts/security_preflight.sh [--strict]

Checks:
  1) Secret-pattern scan in tracked source/docs/scripts
  2) World-writable file check under scripts/
  3) Rust dependency advisory scan via cargo-audit (when available)

Options:
  --strict   Fail if cargo-audit is not installed
USAGE
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --strict)
      strict=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1"
      ;;
  esac
  shift
done

cd "$repo_root"

echo "=== Security Preflight ==="

echo "[1/3] Scanning for likely secrets"
secret_regex='(AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{36,}|xox[baprs]-[A-Za-z0-9-]{10,}|-----BEGIN (RSA|OPENSSH|EC|DSA|PGP) PRIVATE KEY-----|AIza[0-9A-Za-z_-]{35})'

# Unique per-invocation path. A fixed /tmp name races when two runners on the
# same host execute this script concurrently, which is now possible because the
# gate runs as its own job on a host that hosts many runners.
scan_out=$(mktemp "${TMPDIR:-/tmp}/jcode-secret-scan.XXXXXX")
trap 'rm -f "$scan_out"' EXIT

set +e
mapfile -d '' tracked_files < <(git ls-files -z)
scan_status=1
if [[ "${#tracked_files[@]}" -gt 0 ]]; then
  if command -v rg >/dev/null 2>&1; then
    rg -n --color=never -e "$secret_regex" \
      --glob '!Cargo.lock' --glob '!*.snap' --glob '!*.png' --glob '!*.jpg' --glob '!*.jpeg' \
      --glob '!*.gif' --glob '!*.svg' --glob '!*.pdf' --glob '!*.woff' --glob '!*.woff2' --glob '!*.ttf' \
      "${tracked_files[@]}" > "$scan_out"
    scan_status=$?
  else
    scan_files=()
    for tracked_file in "${tracked_files[@]}"; do
      case "$tracked_file" in
        Cargo.lock|*.snap|*.png|*.jpg|*.jpeg|*.gif|*.svg|*.pdf|*.woff|*.woff2|*.ttf)
          ;;
        *)
          scan_files+=("$tracked_file")
          ;;
      esac
    done
    if [[ "${#scan_files[@]}" -gt 0 ]]; then
      grep -I -n -E "$secret_regex" "${scan_files[@]}" > "$scan_out"
      scan_status=$?
    fi
  fi
fi
set -e

if [[ "$scan_status" -gt 1 ]]; then
  die "secret scan failed to execute"
fi

if [[ -s "$scan_out" ]]; then
  cat "$scan_out"
  die "potential secret material detected"
fi

echo "[2/3] Checking script permissions"
if find scripts -type f -perm -0002 -print -quit | grep -q .; then
  find scripts -type f -perm -0002 -print
  die "world-writable files detected under scripts/"
fi

echo "[3/3] Dependency advisories (cargo-audit)"
audit_ignores=(
  # Documented in docs/SECURITY_DEPENDENCIES.md. These are transitive
  # advisories with tracked remediation paths; keep them visible in the triage
  # doc while preventing unrelated CI/release work from being blocked.
  --ignore RUSTSEC-2026-0141 # lettre via notify-email, Boring TLS backend not used by jcode
  --ignore RUSTSEC-2026-0387 # crypto-bigint via aws-sigv4 -> aws-sdk-bedrockruntime 1.136.0 (pinned); bedrock provider optional; constant-time sig verification not used in our path. Remediation: bump aws-sdk-bedrockruntime to >=1.152.0 once compatible with aws-smithy-runtime-api.
  --ignore RUSTSEC-2026-0099 # rustls-webpki via rustls stack, awaiting upstream upgrade
  --ignore RUSTSEC-2026-0104 # rustls-webpki via rustls stack, awaiting upstream upgrade
  --ignore RUSTSEC-2026-0098 # rustls-webpki via rustls stack, awaiting upstream upgrade
  --ignore RUSTSEC-2026-0049 # rustls-webpki via rustls stack, awaiting upstream upgrade
  --ignore RUSTSEC-2026-0187 # lopdf via pdf-extract 0.8.2 (pins lopdf 0.34); PDF text extraction only, awaiting pdf-extract upgrade to lopdf >=0.42
  --ignore RUSTSEC-2026-0194 # quick-xml via wayland-scanner (proc-macro); parses trusted Wayland protocol XML at build time only, never untrusted input at runtime
  --ignore RUSTSEC-2026-0195 # quick-xml via wayland-scanner (proc-macro); same build-time-only exposure as RUSTSEC-2026-0194
  --ignore RUSTSEC-2026-0665 # lettre 0.11.24 path traversal in FileTransport::read (baseline; remediation: upgrade lettre to >=0.11.26)
  --ignore RUSTSEC-2026-0666 # lettre 0.11.24 quadratic line-ending conversion DoS (baseline; remediation: upgrade lettre to >=0.11.26)
  --ignore RUSTSEC-2026-0667 # lettre 0.11.24 predictable MIME boundaries on wasm32 allow MIME part injection (baseline; remediation: upgrade lettre to >=0.11.26)
  --ignore RUSTSEC-2026-0668 # lettre 0.11.24 CR/LF in custom header names allow header injection (baseline; remediation: upgrade lettre to >=0.11.26)
  --ignore RUSTSEC-2026-0669 # lettre 0.11.24 SMTP command injection via line breaks (baseline; remediation: upgrade lettre to >=0.11.26)
  --ignore RUSTSEC-2026-0649 # serde_json 1.0.149 RawValue from Map skips JSON validation (baseline; remediation: upgrade serde_json to >=1.0.157)
  --ignore RUSTSEC-2026-0650 # serde_json 1.0.149 stack overflow parsing Value from untrusted input (baseline; remediation: upgrade serde_json to >=1.0.157)
  --ignore RUSTSEC-2026-0659 # serde_json 1.0.149 bool map key can yield non-UTF-8 error message (baseline; remediation: upgrade serde_json to >=1.0.156)
  --ignore RUSTSEC-2026-0221 # event-listener 5.4.1 allows !Send tags across threads via StackSlot (transitive baseline; remediation: upgrade event-listener to >=5.4.2)
  --ignore RUSTSEC-2026-0709 # rquickjs-sys 0.14.0 vendors quickjs-ng with known UAF bugs (baseline; codemode JS engine; remediation: upgrade rquickjs to >=0.15.0)
)
# Run cargo-audit through whichever entry point actually exists.
#
# The check below used to test for `cargo-audit` on PATH and then invoke
# `cargo audit`. Those are different programs: `cargo-audit` is the standalone
# binary, `cargo audit` is the cargo subcommand that requires the Rust
# toolchain to be installed. On the self-hosted desk runner the toolchain is
# not on PATH for the runner service (cargo lives in ~/.cargo/bin, which the
# runner's PATH does not include), so `command -v cargo-audit` succeeded and
# the very next line died with "cargo: command not found" (exit 127).
#
# Prefer the standalone binary when it is present, since that is what the
# CI job installs into ~/.install-action/bin, and fall back to the cargo
# subcommand only when cargo itself is reachable.
if command -v cargo-audit >/dev/null 2>&1; then
  cargo-audit audit "${audit_ignores[@]}"
elif command -v cargo >/dev/null 2>&1 && cargo audit --version >/dev/null 2>&1; then
  cargo audit "${audit_ignores[@]}"
else
  if [[ "$strict" -eq 1 ]]; then
    die "cargo-audit is not installed (install with: cargo install cargo-audit --locked)"
  fi
  echo "warning: cargo-audit not installed; skipping advisory check"
fi

echo "=== Security preflight passed ==="
