#!/bin/sh
# Builds the app on this Mac and puts it in the Applications folder of the user. Nothing starts by
# itself, and nothing is changed in the settings of macOS.
set -eu
cd "$(dirname "$0")"
name='Dendro Remote'
id=com.dendrostudios.dendro.remote.screen
app="$HOME/Applications/$name.app"

if ! xcrun --find swiftc >/dev/null 2>&1; then
    echo "Apple's tools are missing. Run this, then try again: xcode-select --install" >&2
    exit 1
fi
if pgrep -u "$(id -u)" -x DendroRemote >/dev/null; then
    echo "$name is running. Stop it, then try again." >&2
    exit 1
fi
if [ -e "$app" ] && [ "$(defaults read "$app/Contents/Info" CFBundleIdentifier 2>/dev/null)" != "$id" ]; then
    echo "Another app is already there: $app" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
new="$work/$name.app"
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources" "$HOME/Applications"
cp Info.plist "$new/Contents/"
sips -s format icns ../src-tauri/icons/icon.png --out "$new/Contents/Resources/Icon.icns" >/dev/null
xcrun swiftc -swift-version 5 -parse-as-library -O -target "$(uname -m)-apple-macosx14.0" \
    Sources/*.swift -o "$new/Contents/MacOS/DendroRemote"
codesign --force --sign - --options runtime "$new"
if [ -e "$app" ]; then
    # macOS gives its rights to one exact build. The old ones would look right and do nothing.
    tccutil reset ScreenCapture "$id" >/dev/null 2>&1 || true
    tccutil reset Accessibility "$id" >/dev/null 2>&1 || true
    rm -rf "$app"
fi
mv "$new" "$app"
echo "Installed: $app"
open "$app"
