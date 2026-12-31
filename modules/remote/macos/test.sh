#!/bin/sh
# Checks everything that needs neither the screen nor the rights of macOS.
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
xcrun swiftc -swift-version 5 -parse-as-library -warnings-as-errors \
    -target "$(uname -m)-apple-macosx14.0" \
    Sources/Wire.swift Sources/Request.swift Sources/Input.swift Sources/OrderedH264.swift \
    Sources/Video.swift Tests/Tests.swift -o "$work/tests"
"$work/tests" "$@"
