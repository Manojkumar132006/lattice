#!/bin/sh
# Opt-in PreToolUse hook template for Lattice (`lt`).
# Nudges/redirects raw file-read and grep calls on supported source files
# toward Lattice MCP symbol tools (`lt_get_symbol_skeleton`, `lt_get_token_slice`,
# `lt_find_symbols`), while allowing non-source files through silently.

set -eu

PAYLOAD="$(cat)"
[ -z "$PAYLOAD" ] && exit 0

# Extract tool_name from JSON payload without requiring jq/python.
TOOL_NAME="$(printf '%s' "$PAYLOAD" | sed -n 's/.*"tool_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
[ -z "$TOOL_NAME" ] && exit 0

# Always allow Lattice MCP tools.
case "$TOOL_NAME" in
  lt_*) exit 0 ;;
esac

# Extract file_path or path if present.
TARGET_PATH="$(printf '%s' "$PAYLOAD" | sed -n 's/.*"file_path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
if [ -z "$TARGET_PATH" ]; then
  TARGET_PATH="$(printf '%s' "$PAYLOAD" | sed -n 's/.*"path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
fi

is_supported_source() {
  case "$1" in
    *.rs|*.ts|*.tsx|*.js|*.jsx|*.mjs|*.cjs|*.py|*.go|*.java|*.c|*.h|*.cpp|*.cc|*.cxx|*.hpp|*.hh|*.cs|*.rb)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

is_non_source_file() {
  case "$1" in
    *.md|*.txt|*.toml|*.json|*.yaml|*.yml|*.lock|*.env|*.csv|*.svg|*.png)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

case "$TOOL_NAME" in
  read_file|Read|view_file)
    if [ -n "$TARGET_PATH" ] && is_supported_source "$TARGET_PATH"; then
      printf '{"decision":"nudge","reason":"Use lt_get_symbol_skeleton(file_path: \\"%s\\") for structure or lt_get_token_slice(symbol_name: ...) for a symbol body instead of raw file reads."}\n' "$TARGET_PATH"
    fi
    ;;
  grep|Grep|grep_search|ripgrep|rg)
    if [ -n "$TARGET_PATH" ] && is_non_source_file "$TARGET_PATH"; then
      exit 0
    fi
    printf '{"decision":"nudge","reason":"Use lt_find_symbols(query: ...) instead of raw grep to locate definitions, line spans, and callers at ~80-90%% fewer tokens."}\n'
    ;;
esac

exit 0
