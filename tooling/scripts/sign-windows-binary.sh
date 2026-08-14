#!/usr/bin/env bash
set -euo pipefail

input=${1:?usage: sign-windows-binary.sh <windows-binary>}
certificate_secret=/run/secrets/windows_signing_certificate_base64
password_secret=/run/secrets/windows_signing_certificate_password

if [[ ! -s "$certificate_secret" || ! -s "$password_secret" ]]; then
  echo "Windows signing secrets are not configured; leaving $(basename "$input") unsigned."
  exit 0
fi

certificate=$(mktemp)
signed_output=$(mktemp --suffix=.exe)
trap 'rm -f "$certificate" "$signed_output"' EXIT

base64 --decode "$certificate_secret" > "$certificate"
osslsigncode sign \
  -pkcs12 "$certificate" \
  -readpass "$password_secret" \
  -n "Macro" \
  -ts "http://timestamp.digicert.com" \
  -in "$input" \
  -out "$signed_output"
mv "$signed_output" "$input"
