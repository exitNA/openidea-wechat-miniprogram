#!/usr/bin/env bash
set -euo pipefail
cd "$RUNNER_TEMP"
curl -fsSL --retry 3 https://github.com/l0ng-ai/openidea/releases/download/v0.1.63/openidea-plugin-linux-x86_64.gz -o cli.gz
echo 'f233800d86c15d880c111f4fc8b439993efdc8de7a8636891afcc91313b11f7f  cli.gz' | sha256sum -c -
mkdir plugin-bin
gzip -dc cli.gz > plugin-bin/openidea-plugin
chmod 755 plugin-bin/openidea-plugin
echo "$PWD/plugin-bin" >> "$GITHUB_PATH"
