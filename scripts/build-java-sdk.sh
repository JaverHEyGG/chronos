#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
JAVA_ROOT="$REPO_ROOT/sdk/java"
OUT_DIR="$JAVA_ROOT/out"

mkdir -p "$OUT_DIR"
find "$JAVA_ROOT/src" -name "*.java" > "$OUT_DIR/sources.txt"
javac --release 17 -d "$OUT_DIR" @"$OUT_DIR/sources.txt"
javac --release 17 -cp "$OUT_DIR" -d "$OUT_DIR" "$JAVA_ROOT/examples/ChestProbe.java"
java -cp "$OUT_DIR" dev.chronos.adapter.SdkSelfTest
