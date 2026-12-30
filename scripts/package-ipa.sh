#!/usr/bin/env bash
# Wraps a built Nibla.app into an unsigned .ipa, the file Sideloadly installs.
# Sideloadly signs it on the laptop, so no Apple password or certificate is ever on GitHub.
# Usage: package-ipa.sh <Nibla.app> <expected commit> <output.ipa>
set -euo pipefail

app=$1 commit=$2 output=$3
fail() { echo "error: $1" >&2; exit 1; }
plist() { plutil -extract "$1" raw -o - "$app/Info.plist"; }

# Check that this is an iPad build of the commit we think it is before anyone installs it.
[[ $(plist NiblaCommit) == "$commit" ]] || fail "the app says it is commit $(plist NiblaCommit), not $commit"
[[ $(plist UIDeviceFamily.0) == 2 ]] || fail "not an iPad app"
[[ $(plist CFBundleSupportedPlatforms.0) == iPhoneOS ]] || fail "built for the simulator, not a real iPad"
[[ $(lipo -archs "$app/$(plist CFBundleExecutable)") == arm64 ]] || fail "wrong processor type"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/Payload"
cp -R "$app" "$work/Payload/"
(cd "$work" && zip -qry app.ipa Payload)
mkdir -p "$(dirname "$output")"
mv "$work/app.ipa" "$output"
echo "Packaged $output"
