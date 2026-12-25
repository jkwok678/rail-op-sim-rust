#!/usr/bin/env bash
# Package Rail Ops Sim into a macOS .app bundle, optionally signing, notarizing,
# building a .dmg / .zip archive, writing SHA256SUMS.txt, and emitting latest.json.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_DISPLAY_NAME="Rail Ops Sim"
APP_BUNDLE_NAME="Rail Ops Sim.app"
EXECUTABLE_NAME="rail-app"
BUNDLE_ID="io.github.jkwok678.rail-op-sim"
ARCHIVE_PREFIX="Rail-Ops-Sim"
INFO_PLIST_TEMPLATE="$REPO_ROOT/packaging/macos/Info.plist"
ENTITLEMENTS_PLIST="$REPO_ROOT/packaging/macos/entitlements.plist"
ICON_SCRIPT="$REPO_ROOT/packaging/macos/make-icon.sh"
MIN_MACOS="12.0"

OUT_DIR="$REPO_ROOT/dist"
BINARY_PATH=""
TARGET_TRIPLE=""
UNIVERSAL=0
SKIP_BUILD=0
BUILD_DMG=0
BUILD_ZIP=0
REQUIRE_SIGN=0
DO_NOTARIZE=0
WRITE_MANIFEST=0
VERSION_OVERRIDE=""
BUILD_NUMBER=""
ARCH_OVERRIDE=""
REPO_SLUG="${GITHUB_REPOSITORY:-}"

usage() {
	cat <<'EOF'
Usage: scripts/bundle-macos.sh [options]

Options:
  --binary <path>        Use an existing compiled rail-app binary
  --out <dir>            Output directory (default: dist)
  --target <triple>      Cargo target triple (e.g. aarch64-apple-darwin)
  --universal            Build arm64 + x86_64 and combine with lipo
  --skip-build           Skip cargo build (requires --binary or existing target binary)
  --version <ver>        Override version (default: workspace version in Cargo.toml)
  --build-number <num>   Override CFBundleVersion (default: version)
  --arch <arch>          Override archive arch label (arm64, x86_64, universal)
  --repo <owner/name>    GitHub repo slug for release URLs in latest.json
  --dmg                  Create a compressed .dmg with an Applications symlink
  --zip                  Create a .zip archive of the .app bundle
  --sign                 Require Developer ID signing via APPLE_SIGNING_IDENTITY
  --notarize             Notarize and staple using Apple notarytool credentials
  --manifest             Write latest.json update manifest
  -h, --help             Show this help message

Signing environment variables:
  APPLE_SIGNING_IDENTITY  Developer ID Application identity (enables hardened-runtime signing).
                          When unset (and --sign is not passed), the app is ad-hoc signed.

Notarization environment variables (when --notarize is passed, choose one set):
  1. App Store Connect API key:
     APPLE_NOTARY_KEY_PATH, APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER
  2. Apple ID:
     APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD
EOF
}

die() {
	printf 'error: %s\n' "$*" >&2
	exit 1
}

while [ "$#" -gt 0 ]; do
	case "$1" in
		--binary)
			[ "$#" -ge 2 ] || die "--binary requires a path"
			BINARY_PATH="$2"
			shift 2
			;;
		--out)
			[ "$#" -ge 2 ] || die "--out requires a directory"
			OUT_DIR="$2"
			shift 2
			;;
		--target)
			[ "$#" -ge 2 ] || die "--target requires a target triple"
			TARGET_TRIPLE="$2"
			shift 2
			;;
		--universal)
			UNIVERSAL=1
			shift
			;;
		--skip-build)
			SKIP_BUILD=1
			shift
			;;
		--version)
			[ "$#" -ge 2 ] || die "--version requires a value"
			VERSION_OVERRIDE="$2"
			shift 2
			;;
		--build-number)
			[ "$#" -ge 2 ] || die "--build-number requires a value"
			BUILD_NUMBER="$2"
			shift 2
			;;
		--arch)
			[ "$#" -ge 2 ] || die "--arch requires a value"
			ARCH_OVERRIDE="$2"
			shift 2
			;;
		--repo)
			[ "$#" -ge 2 ] || die "--repo requires owner/name"
			REPO_SLUG="$2"
			shift 2
			;;
		--dmg)
			BUILD_DMG=1
			shift
			;;
		--zip)
			BUILD_ZIP=1
			shift
			;;
		--sign)
			REQUIRE_SIGN=1
			shift
			;;
		--notarize)
			DO_NOTARIZE=1
			shift
			;;
		--manifest)
			WRITE_MANIFEST=1
			shift
			;;
		-h|--help)
			usage
			exit 0
			;;
		*)
			die "unknown option: $1 (see --help)"
			;;
	esac
done

[ "$(uname -s)" = "Darwin" ] || die "bundle-macos.sh must be run on macOS"

# Validate template plists before doing any heavy work.
/usr/bin/plutil -lint "$INFO_PLIST_TEMPLATE" >/dev/null
/usr/bin/plutil -lint "$ENTITLEMENTS_PLIST" >/dev/null

read_cargo_version() {
	/usr/bin/python3 - "$REPO_ROOT/Cargo.toml" <<'PYEOF'
import sys

section = ""
with open(sys.argv[1], "r", encoding="utf-8") as f:
    for raw in f:
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip()
            continue
        if section == "workspace.package" and line.startswith("version"):
            _, _, rhs = line.partition("=")
            print(rhs.strip().strip('"').strip("'"))
            sys.exit(0)
sys.exit(1)
PYEOF
}

VERSION="${VERSION_OVERRIDE:-$(read_cargo_version)}"
VERSION="${VERSION#v}"
[ -n "$VERSION" ] || die "could not determine version from Cargo.toml"
BUILD_NUMBER="${BUILD_NUMBER:-$VERSION}"

detect_repo_slug() {
	local url
	url="$(git -C "$REPO_ROOT" remote get-url origin 2>/dev/null || true)"
	if [ -z "$url" ]; then
		echo "jkwok678/rail-op-sim-rust"
		return
	fi
	# Match git@github.com:owner/repo.git or https://github.com/owner/repo.git
	url="${url%.git}"
	case "$url" in
		*github.com:*)
			echo "${url#*github.com:}"
			;;
		*github.com/*)
			echo "${url#*github.com/}"
			;;
		*)
			echo "jkwok678/rail-op-sim-rust"
			;;
	esac
}

if [ -z "$REPO_SLUG" ]; then
	REPO_SLUG="$(detect_repo_slug)"
fi

if [ "$UNIVERSAL" -eq 1 ] && [ -n "$TARGET_TRIPLE" ]; then
	die "--universal and --target cannot be used together"
fi

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
	SIGN_MODE="developer-id"
elif [ "$REQUIRE_SIGN" -eq 1 ]; then
	die "--sign requires APPLE_SIGNING_IDENTITY to be set"
else
	SIGN_MODE="ad-hoc"
fi

NOTARY_ARGS=()
if [ "$DO_NOTARIZE" -eq 1 ]; then
	[ "$SIGN_MODE" = "developer-id" ] || die "--notarize requires Developer ID signing (set APPLE_SIGNING_IDENTITY)"
	if [ -n "${APPLE_NOTARY_KEY_PATH:-}" ] && [ -n "${APPLE_NOTARY_KEY_ID:-}" ] && [ -n "${APPLE_NOTARY_ISSUER:-}" ]; then
		[ -f "$APPLE_NOTARY_KEY_PATH" ] || die "APPLE_NOTARY_KEY_PATH not found: $APPLE_NOTARY_KEY_PATH"
		NOTARY_ARGS=(--key "$APPLE_NOTARY_KEY_PATH" --key-id "$APPLE_NOTARY_KEY_ID" --issuer "$APPLE_NOTARY_ISSUER")
	elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
		NOTARY_ARGS=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD")
	else
		die "--notarize requires either (APPLE_NOTARY_KEY_PATH, APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER) or (APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD)"
	fi
fi

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

# Build or locate the binary.
if [ -n "$BINARY_PATH" ]; then
	[ -f "$BINARY_PATH" ] || die "binary not found: $BINARY_PATH"
	RESOLVED_BINARY="$BINARY_PATH"
elif [ "$UNIVERSAL" -eq 1 ]; then
	[ "$SKIP_BUILD" -eq 0 ] || die "--universal cannot be combined with --skip-build without --binary"
	echo "Building arm64 and x86_64 release binaries..."
	cargo build --release --locked -p rail-app --target aarch64-apple-darwin
	cargo build --release --locked -p rail-app --target x86_64-apple-darwin
	RESOLVED_BINARY="$TMP_DIR/$EXECUTABLE_NAME"
	/usr/bin/lipo -create \
		"$REPO_ROOT/target/aarch64-apple-darwin/release/$EXECUTABLE_NAME" \
		"$REPO_ROOT/target/x86_64-apple-darwin/release/$EXECUTABLE_NAME" \
		-output "$RESOLVED_BINARY"
	echo "Created universal binary: $(/usr/bin/lipo -archs "$RESOLVED_BINARY")"
elif [ -n "$TARGET_TRIPLE" ]; then
	if [ "$SKIP_BUILD" -eq 0 ]; then
		echo "Building release binary for $TARGET_TRIPLE..."
		cargo build --release --locked -p rail-app --target "$TARGET_TRIPLE"
	fi
	RESOLVED_BINARY="$REPO_ROOT/target/$TARGET_TRIPLE/release/$EXECUTABLE_NAME"
else
	if [ "$SKIP_BUILD" -eq 0 ]; then
		echo "Building release binary..."
		cargo build --release --locked -p rail-app
	fi
	RESOLVED_BINARY="$REPO_ROOT/target/release/$EXECUTABLE_NAME"
fi

[ -f "$RESOLVED_BINARY" ] || die "binary not found: $RESOLVED_BINARY"

# Determine architecture label for archive filenames and manifest.
if [ -n "$ARCH_OVERRIDE" ]; then
	ARCH_LABEL="$ARCH_OVERRIDE"
else
	ARCHS="$(/usr/bin/lipo -archs "$RESOLVED_BINARY" 2>/dev/null || uname -m)"
	if echo "$ARCHS" | grep -q "arm64" && echo "$ARCHS" | grep -q "x86_64"; then
		ARCH_LABEL="universal"
	elif echo "$ARCHS" | grep -q "arm64"; then
		ARCH_LABEL="arm64"
	elif echo "$ARCHS" | grep -q "x86_64"; then
		ARCH_LABEL="x86_64"
	else
		ARCH_LABEL="$(uname -m)"
	fi
fi

# Assemble the .app bundle.
APP_PATH="$OUT_DIR/$APP_BUNDLE_NAME"
rm -rf "$APP_PATH"
mkdir -p "$APP_PATH/Contents/MacOS" "$APP_PATH/Contents/Resources"

cp "$RESOLVED_BINARY" "$APP_PATH/Contents/MacOS/$EXECUTABLE_NAME"
chmod +x "$APP_PATH/Contents/MacOS/$EXECUTABLE_NAME"

# Copy license for GPL-3.0 compliance.
if [ -f "$REPO_ROOT/LICENSE" ]; then
	cp "$REPO_ROOT/LICENSE" "$APP_PATH/Contents/Resources/LICENSE"
fi

# Render app icon.
"$ICON_SCRIPT" "$APP_PATH/Contents/Resources/AppIcon.icns"

# Render Info.plist from template and validate it.
/usr/bin/python3 - "$INFO_PLIST_TEMPLATE" "$APP_PATH/Contents/Info.plist" "$VERSION" "$BUILD_NUMBER" <<'PYEOF'
import sys

src, dst, version, build_number = sys.argv[1:5]
with open(src, "r", encoding="utf-8") as f:
    text = f.read()
text = text.replace("__VERSION__", version).replace("__BUILD_NUMBER__", build_number)
with open(dst, "w", encoding="utf-8") as f:
    f.write(text)
PYEOF
/usr/bin/plutil -lint "$APP_PATH/Contents/Info.plist" >/dev/null

printf 'APPL????' > "$APP_PATH/Contents/PkgInfo"

# Code sign the app bundle.
if [ "$SIGN_MODE" = "developer-id" ]; then
	echo "Signing $APP_BUNDLE_NAME with Developer ID: $APPLE_SIGNING_IDENTITY"
	/usr/bin/codesign --force --options runtime --timestamp \
		--entitlements "$ENTITLEMENTS_PLIST" \
		--sign "$APPLE_SIGNING_IDENTITY" \
		"$APP_PATH"
else
	echo "Ad-hoc signing $APP_BUNDLE_NAME (set APPLE_SIGNING_IDENTITY for Developer ID signing)"
	/usr/bin/codesign --force --options runtime \
		--entitlements "$ENTITLEMENTS_PLIST" \
		--sign - \
		"$APP_PATH"
fi

/usr/bin/codesign --verify --deep --strict --verbose=2 "$APP_PATH"

# Notarize and staple the .app bundle before packing archives so stapled tickets are included.
NOTARIZED="false"
if [ "$DO_NOTARIZE" -eq 1 ]; then
	NOTARY_ZIP="$TMP_DIR/${ARCHIVE_PREFIX}-notarize.zip"
	echo "Archiving $APP_BUNDLE_NAME for Apple notarization..."
	/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$APP_PATH" "$NOTARY_ZIP"
	echo "Submitting $APP_BUNDLE_NAME to Apple notary service..."
	xcrun notarytool submit "$NOTARY_ZIP" "${NOTARY_ARGS[@]}" --wait
	echo "Stapling notarization ticket to $APP_BUNDLE_NAME..."
	xcrun stapler staple "$APP_PATH"
	xcrun stapler validate "$APP_PATH"
	spctl --assess --type execute --verbose=4 "$APP_PATH"
	NOTARIZED="true"
fi

ARCHIVES=()
DMG_NAME=""
ZIP_NAME=""

if [ "$BUILD_ZIP" -eq 1 ]; then
	ZIP_NAME="${ARCHIVE_PREFIX}-${VERSION}-macos-${ARCH_LABEL}.zip"
	ZIP_PATH="$OUT_DIR/$ZIP_NAME"
	rm -f "$ZIP_PATH"
	echo "Creating $ZIP_NAME..."
	/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$APP_PATH" "$ZIP_PATH"
	ARCHIVES+=("$ZIP_NAME")
fi

if [ "$BUILD_DMG" -eq 1 ]; then
	DMG_NAME="${ARCHIVE_PREFIX}-${VERSION}-macos-${ARCH_LABEL}.dmg"
	DMG_PATH="$OUT_DIR/$DMG_NAME"
	DMG_STAGE="$TMP_DIR/dmg-stage"
	rm -f "$DMG_PATH"
	mkdir -p "$DMG_STAGE"
	/usr/bin/ditto "$APP_PATH" "$DMG_STAGE/$APP_BUNDLE_NAME"
	ln -s /Applications "$DMG_STAGE/Applications"
	echo "Creating $DMG_NAME..."
	/usr/bin/hdiutil create \
		-volname "$APP_DISPLAY_NAME" \
		-srcfolder "$DMG_STAGE" \
		-ov \
		-format UDZO \
		"$DMG_PATH" >/dev/null
	if [ "$SIGN_MODE" = "developer-id" ]; then
		echo "Signing $DMG_NAME..."
		/usr/bin/codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$DMG_PATH"
	fi
	if [ "$DO_NOTARIZE" -eq 1 ]; then
		echo "Submitting $DMG_NAME to Apple notary service..."
		xcrun notarytool submit "$DMG_PATH" "${NOTARY_ARGS[@]}" --wait
		echo "Stapling notarization ticket to $DMG_NAME..."
		xcrun stapler staple "$DMG_PATH"
		xcrun stapler validate "$DMG_PATH"
		spctl --assess --type open --context context:primary-signature --verbose=4 "$DMG_PATH"
	fi
	ARCHIVES+=("$DMG_NAME")
fi

# Generate SHA256SUMS.txt for all packaged archives.
if [ "${#ARCHIVES[@]}" -gt 0 ]; then
	(
		cd "$OUT_DIR"
		/usr/bin/shasum -a 256 "${ARCHIVES[@]}" > SHA256SUMS.txt
	)
	echo "Wrote $OUT_DIR/SHA256SUMS.txt"
fi

# Generate latest.json update manifest.
if [ "$WRITE_MANIFEST" -eq 1 ]; then
	/usr/bin/python3 - "$OUT_DIR" "$APP_DISPLAY_NAME" "$BUNDLE_ID" "$VERSION" "$ARCH_LABEL" "$MIN_MACOS" "$REPO_SLUG" "$SIGN_MODE" "$NOTARIZED" "$DMG_NAME" "$ZIP_NAME" <<'PYEOF'
import datetime
import hashlib
import json
import os
import sys

(
    out_dir,
    app_name,
    bundle_id,
    version,
    arch,
    min_macos,
    repo_slug,
    sign_mode,
    notarized_str,
    dmg_name,
    zip_name,
) = sys.argv[1:12]

tag = f"v{version}"
release_url = f"https://github.com/{repo_slug}/releases/tag/{tag}"
base_dl = f"https://github.com/{repo_slug}/releases/download/{tag}"

def file_entry(name, kind):
    path = os.path.join(out_dir, name)
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return {
        "kind": kind,
        "filename": name,
        "url": f"{base_dl}/{name}",
        "sha256": h.hexdigest(),
        "size_bytes": os.path.getsize(path),
    }

artifacts = []
if dmg_name:
    artifacts.append(file_entry(dmg_name, "dmg"))
if zip_name:
    artifacts.append(file_entry(zip_name, "zip"))

primary = artifacts[0] if artifacts else None
manifest = {
    "app": app_name,
    "bundle_id": bundle_id,
    "version": version,
    "tag": tag,
    "platform": "macos",
    "arch": arch,
    "minimum_macos": min_macos,
    "release_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "release_url": release_url,
    "notes_url": release_url,
    "download_url": primary["url"] if primary else None,
    "sha256": primary["sha256"] if primary else None,
    "signed": sign_mode,
    "notarized": notarized_str == "true",
    "artifacts": artifacts,
}

out_path = os.path.join(out_dir, "latest.json")
with open(out_path, "w", encoding="utf-8") as f:
    json.dump(manifest, f, indent=2)
    f.write("\n")
print(f"Wrote {out_path}")
PYEOF
fi

echo "Done! Output in $OUT_DIR:"
ls -lh "$OUT_DIR"
