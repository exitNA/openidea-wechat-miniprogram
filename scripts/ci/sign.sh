#!/usr/bin/env bash
set -euo pipefail
: "${OPENIDEA_PLUGIN_SIGNING_KEY:?Missing release environment signing key}"
umask 077
seed=$OPENIDEA_PLUGIN_SIGNING_KEY
unset OPENIDEA_PLUGIN_SIGNING_KEY
key=$(mktemp "$RUNNER_TEMP/publisher.XXXXXXXX")
trap 'rm -f "$key"' EXIT
chmod 600 "$key"
printf '%s' "$seed" > "$key"
unset seed
openidea-plugin pack . --publisher exitna --key "$key" --out "$RUNNER_TEMP/release/$PACKAGE"
