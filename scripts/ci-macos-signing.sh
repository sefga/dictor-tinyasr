#!/usr/bin/env bash
set -euo pipefail

# Настройка и очистка временной связки ключей macOS в CI (GitHub Actions)
# для импорта сертификата подписи .p12 без интерактивных запросов.
# При отсутствии секрета MACOS_CERT_P12 скрипт завершается успешно и оставляет ad-hoc fallback.

cmd="${1:-}"

cleanup_keychain() {
  local keychain="${DICTOR_CI_KEYCHAIN:-}"
  local cert_dir="${DICTOR_CI_CERT_DIR:-}"

  if [ -n "$keychain" ]; then
    security delete-keychain "$keychain" >/dev/null 2>&1 || true
  fi
  if [ -n "$cert_dir" ] && [ -d "$cert_dir" ]; then
    rm -rf "$cert_dir"
  fi
}

setup_keychain() {
  if [ -z "${MACOS_CERT_P12:-}" ]; then
    echo "==> MACOS_CERT_P12 is not set; falling back to ad-hoc signing."
    return 0
  fi

  local cert_dir
  cert_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/dictor-signing.XXXXXX")"
  local p12_path="$cert_dir/cert.p12"
  local keychain="$cert_dir/dictor-signing.keychain-db"
  local kc_pass
  kc_pass="$(openssl rand -hex 24)"

  # Сохраняем переменные для шага cleanup даже в случае сбоя на середине
  if [ -n "${GITHUB_ENV:-}" ]; then
    {
      echo "DICTOR_CI_CERT_DIR=$cert_dir"
      echo "DICTOR_CI_KEYCHAIN=$keychain"
    } >> "$GITHUB_ENV"
  fi

  # Декодируем base64 .p12 (совместимо с GNU и BSD base64 на macOS)
  if ! printf '%s' "$MACOS_CERT_P12" | tr -d '[:space:]' | base64 --decode > "$p12_path" 2>/dev/null; then
    printf '%s' "$MACOS_CERT_P12" | tr -d '[:space:]' | base64 -D > "$p12_path"
  fi

  if [ ! -s "$p12_path" ]; then
    echo "ERROR: MACOS_CERT_P12 decoded to an empty file." >&2
    rm -rf "$cert_dir"
    exit 1
  fi

  security create-keychain -p "$kc_pass" "$keychain"
  security set-keychain-settings -lut 3600 "$keychain"
  security unlock-keychain -p "$kc_pass" "$keychain"

  # Добавляем временный keychain к текущему списку поиска, сохраняя системные
  local existing_keychains=()
  while IFS= read -r line; do
    line="${line#"${line%%[![:space:]]*}"}"
    line="${line%\"}"
    line="${line#\"}"
    if [ -n "$line" ]; then
      existing_keychains+=("$line")
    fi
  done < <(security list-keychains -d user)
  if [ "${#existing_keychains[@]}" -gt 0 ]; then
    security list-keychains -d user -s "$keychain" "${existing_keychains[@]}"
  else
    security list-keychains -d user -s "$keychain"
  fi

  security import "$p12_path" \
    -k "$keychain" \
    -P "${MACOS_CERT_PASSWORD:-}" \
    -f pkcs12 \
    -A \
    -T /usr/bin/codesign \
    -T /usr/bin/security

  # Разрешаем codesign неинтерактивный доступ к приватному ключу на macOS CI
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$kc_pass" "$keychain" >/dev/null
  rm -f "$p12_path"

  local resolved_id=""
  if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
    resolved_id="$MACOS_SIGN_IDENTITY"
  else
    resolved_id="$(security find-identity -v -p codesigning "$keychain" | awk '/^[[:space:]]*[0-9]+\)/ { print $2; exit }')"
  fi

  if [ -z "$resolved_id" ]; then
    echo "ERROR: No valid codesigning identity found in imported MACOS_CERT_P12." >&2
    security find-identity -v -p codesigning "$keychain" >&2 || true
    cleanup_keychain
    exit 1
  fi

  echo "==> Imported macOS signing identity ($resolved_id) into temporary keychain."
  if [ -n "${GITHUB_ENV:-}" ]; then
    echo "CODESIGN_IDENTITY=$resolved_id" >> "$GITHUB_ENV"
  fi
}

case "$cmd" in
  setup)
    setup_keychain
    ;;
  cleanup)
    cleanup_keychain
    ;;
  *)
    echo "Usage: $0 <setup|cleanup>" >&2
    exit 1
    ;;
esac
