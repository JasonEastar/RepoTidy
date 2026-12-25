#!/bin/bash
# Builds the release binary and wraps it in release/RepoTidy.app (ad-hoc signed).
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)
APP=release/RepoTidy.app

cargo build --release -p repotidy

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp target/release/repotidy "$APP/Contents/MacOS/RepoTidy"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>RepoTidy</string>
    <key>CFBundleDisplayName</key><string>RepoTidy</string>
    <key>CFBundleIdentifier</key><string>dev.repotidy.app</string>
    <key>CFBundleExecutable</key><string>RepoTidy</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>14.4</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

codesign --force --sign - "$APP" >/dev/null 2>&1
echo "Built $APP ($(du -sh "$APP" | cut -f1))"
