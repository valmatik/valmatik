#!/usr/bin/env bash
set -euo pipefail
ver=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])')
if [[ "$GITHUB_REF" == refs/tags/* && "$GITHUB_REF" != "refs/tags/v$ver" ]]; then
  echo "::error::Tag must match workspace version v$ver"
  exit 1
fi
if [[ "${1:-}" == --publish ]]; then
  [[ "$GITHUB_REF" == refs/heads/main || "$GITHUB_REF" == "refs/tags/v$ver" ]] || exit 1
  : "${CARGO_REGISTRY_TOKEN:?Missing Trusted Publishing token}"
fi
for crate in valmatik-tape valmatik-xsd valmatik-rules valmatik; do
  status=$(curl -sS --max-time 30 -o /dev/null -w "%{http_code}" \
    --user-agent "valmatik-release-ci/$ver (https://github.com/valmatik/valmatik)" \
    "https://crates.io/api/v1/crates/$crate/$ver")
  echo "$crate@$ver registry HTTP $status"
  case "$status" in
    200) continue ;;
    404) if [[ "${1:-}" != --publish ]]; then continue; fi ;;
    *) echo "::error::Unexpected crates.io response for $crate ($status)"; exit 1 ;;
  esac
  echo "=== Publishing ${crate}@${ver} ==="
  cargo publish --locked -p "$crate"
  if [ "$crate" != "valmatik" ]; then
    echo "Waiting 30s for crates.io index propagation..."
    sleep 30
  fi
done
