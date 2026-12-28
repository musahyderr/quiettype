#!/usr/bin/env bash
# Puts llama.cpp's own release for macOS or Linux in target/release/engine: the engine for the
# Cohere voices and Tidy Up. Only what llama-server needs, each library once, under the name it
# is looked for. Run from the repository root: bash scripts/engine-unix.sh <the .tar.gz>
# Check the file's SHA-256 first (.github/workflows/build.yml has it).
set -euo pipefail
from=$(mktemp -d)
trap 'rm -rf "$from"' EXIT
tar -xzf "$1" -C "$from" --strip-components=1
final=target/release/engine
to="$final.new" # beside it, so a failed copy never leaves half an engine
rm -rf "$to"; mkdir -p "$to"
cp "$from/llama-server" "$to/"
if [ -f "$from/libllama.1.dylib" ]; then
  cp -L "$from"/libllama-server-impl.dylib "$from"/lib{llama,llama-common,mtmd,ggml,ggml-base,ggml-cpu,ggml-blas,ggml-metal,ggml-rpc}.1.dylib "$to/"
else
  cp -L "$from"/libllama-server-impl.so "$from"/lib{llama,llama-common,mtmd,ggml,ggml-base}.so.1 "$from"/libggml-cpu-*.so "$from"/libggml-vulkan.so "$to/"
fi
chmod 755 "$to/llama-server"
"$to/llama-server" --version
rm -rf "$final"; mv "$to" "$final"
