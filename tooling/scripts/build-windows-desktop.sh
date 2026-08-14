#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
output_dir=${1:-$repo_root/artifacts/windows}
git_rev=$(git -C "$repo_root" rev-parse HEAD)

secret_args=()
cache_args=()
if [[ -n "${WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64:-}" ]]; then
  secret_args+=(--secret id=windows_signing_certificate_base64,env=WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64)
fi
if [[ -n "${WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD:-}" ]]; then
  secret_args+=(--secret id=windows_signing_certificate_password,env=WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD)
fi
if [[ -n "${WINDOWS_DOCKER_CACHE_FROM:-}" ]]; then
  cache_args+=(--cache-from "$WINDOWS_DOCKER_CACHE_FROM")
fi
if [[ -n "${WINDOWS_DOCKER_CACHE_TO:-}" ]]; then
  cache_args+=(--cache-to "$WINDOWS_DOCKER_CACHE_TO")
fi

mkdir -p "$output_dir"
docker buildx build \
  --progress plain \
  --platform linux/amd64 \
  --file "$repo_root/docker/Dockerfile.windows" \
  --target artifact \
  --build-arg "GIT_REV=$git_rev" \
  "${secret_args[@]}" \
  "${cache_args[@]}" \
  --output "type=local,dest=$output_dir" \
  "$repo_root"

echo "Windows installer written to $output_dir"
