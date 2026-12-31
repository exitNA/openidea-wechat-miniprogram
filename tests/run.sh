#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp tests/check.cjs "$tmp/"
cd "$tmp"
base=https://raw.githubusercontent.com/l0ng-ai/openidea/v0.1.63/src
for f in syntaxHighlight renderLineContent rainbowBrackets highlight inlineBg jsTags cssTags; do
  curl -fsSL --retry 2 "$base/editor/core/cm/$f.ts" -o "$f.ts"
done
curl -fsSL --retry 2 "$base/styles/tokens.css" -o tokens.css
echo '{"private":true}' > package.json
npm install --ignore-scripts --no-audit --no-fund @codemirror/lang-css@6.3.1 \
  @codemirror/lang-javascript@6.2.5 \
  @lezer/highlight@1.2.5 esbuild@0.25.11 smol-toml@1.4.2 marked@18.1.1
node_modules/.bin/esbuild syntaxHighlight.ts highlight.ts cssTags.ts jsTags.ts --bundle --platform=node --packages=external --outdir=build
node check.cjs "$root"
