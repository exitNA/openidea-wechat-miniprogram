#!/usr/bin/env bash
# Use the same assertions as tests/run.sh with locked dependencies.
set -euo pipefail
root=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp scripts/ci/package*.json tests/check.cjs "$tmp/"
cd "$tmp"
npm ci --ignore-scripts --no-audit --no-fund
base=$OPENIDEA_SOURCE/src
for f in syntaxHighlight renderLineContent rainbowBrackets highlight inlineBg jsTags cssTags; do
  cp "$base/editor/core/cm/$f.ts" .
done
cp "$base/styles/tokens.css" .
node_modules/.bin/esbuild syntaxHighlight.ts highlight.ts cssTags.ts jsTags.ts \
  --bundle --platform=node --packages=external --outdir=build
node check.cjs "$root"
