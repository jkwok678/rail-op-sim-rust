#!/usr/bin/env bash
# Rules the compiler cannot check. Works with the bash, grep and awk of macOS and Linux.
set -euo pipefail

cd "$(dirname "$0")/.."

failed=0

fail() {
	printf 'guard: %s\n' "$1" >&2
	if [ -n "${2:-}" ]; then
		printf '%s\n' "$2" | sed 's/^/    /' >&2
	fi
	failed=1
}

# 1. Only rail-app may depend on GPUI, directly or not.
for manifest in crates/*/Cargo.toml; do
	name=$(sed -n 's/^name *= *"\(.*\)"/\1/p' "$manifest" | head -n 1)
	[ "$name" = rail-app ] && continue
	# why: captured first, so that a failing `cargo tree` stops the script.
	tree=$(cargo tree -p "$name" --all-features --target all -e normal,build,dev --prefix none)
	found=$(printf '%s\n' "$tree" | grep -E '^gpui([-_][a-z0-9_-]+)? v' | sort -u || true)
	[ -z "$found" ] || fail "$name depends on GPUI" "$found"
done

# 2. Code for one system lives in rail-app/src/platform/.
found=$(find crates -name '*.rs' ! -path 'crates/rail-app/src/platform/*' -exec grep -nHE \
	'target_(os|family|vendor|env)|cfg(_attr|_select)?!?[[:space:]]*[({][[:space:]]*((any|all|not)[[:space:]]*\([[:space:]]*)*(unix|windows)([^a-z_]|$)' \
	{} + | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true)
[ -z "$found" ] || fail 'system-specific code outside crates/rail-app/src/platform/' "$found"

# 3. GPUI comes through gpui-kit only, as two versions in one build would not work together.
found=$(grep -nHE \
	'^[[:space:]]*(gpui|gpui-component)[[:space:]]*(=|\.)|^[[:space:]]*\[.*dependencies\.(gpui|gpui-component)\]|package[[:space:]]*=[[:space:]]*"(gpui|gpui-component)"' \
	Cargo.toml crates/*/Cargo.toml || true)
[ -z "$found" ] || fail 'list gpui-kit, not gpui or gpui-component' "$found"

# 4. A denied lint is fixed, not allowed. Tests may do as they like.
denied=$(awk '
	/^\[/ { section = $0; next }
	section ~ /^\[workspace\.lints\./ && /"(deny|forbid)"/ { split($0, part, /[ =]/); print part[1] }
' Cargo.toml)
[ -n "$denied" ] || fail 'found no denied lints in Cargo.toml'
# why: clippy.toml's lists are enforced too, and allowing `warnings` would hide any of them.
denied="$denied disallowed_types disallowed_methods warnings"
pattern=$(printf '%s' "$denied" | tr -s ' \n' '|')

found=$(find crates -name '*.rs' ! -path '*/tests/*' ! -name tests.rs ! -path '*/benches/*' -exec awk -v lints="$pattern" '
	FNR == 1 { pending = 0; skipping = 0; collecting = 0 }
	# An inline test module ends at the brace that lines up with it, as rustfmt writes it.
	skipping { if ($0 == closing) skipping = 0; next }
	/^[[:space:]]*#\[cfg\(test\)\]/ { pending = 1; next }
	pending && /^[[:space:]]*(pub(\([a-z]+\))? )?mod [a-z0-9_]+ \{/ {
		match($0, /^[[:space:]]*/)
		closing = substr($0, 1, RLENGTH) "}"
		skipping = 1; pending = 0; next
	}
	!/^[[:space:]]*#/ { pending = 0 }
	/^[[:space:]]*\/\// { next }
	!collecting && /#!?\[[[:space:]]*(allow|expect|cfg_attr)[[:space:]]*\(/ {
		collecting = 1; text = ""; depth = 0; start = FNR
	}
	collecting {
		text = text " " $0
		opened = $0; depth += gsub(/\[/, "", opened)
		closed = $0; depth -= gsub(/\]/, "", closed)
		if (depth > 0) next
		collecting = 0
		if (text ~ /cfg_attr[[:space:]]*\([[:space:]]*test[[:space:]]*,/) next
		if (text ~ /(allow|expect)[[:space:]]*\(/ && text ~ ("[^a-z_](" lints ")[^a-z_]"))
			printf "%s:%d:%s\n", FILENAME, start, text
	}
' {} +)
[ -z "$found" ] || fail 'a denied lint is allowed outside tests' "$found"

[ "$failed" -eq 0 ] && echo 'guards: all passed'
exit "$failed"
