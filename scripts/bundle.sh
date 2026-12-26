#!/bin/bash
# Builds release/RepoTidy.app (ad-hoc signed) for this Mac.
# With --universal: one app for Apple silicon and Intel, plus release/RepoTidy.zip
# to copy to another Mac. Needs: rustup target add x86_64-apple-darwin aarch64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)
APP=release/RepoTidy.app

BINARIES=(target/release/repotidy)
if [[ "${1:-}" == "--universal" ]]; then
    BINARIES=()
    for arch in aarch64 x86_64; do
        cargo build --release -p repotidy --target "$arch-apple-darwin"
        BINARIES+=("target/$arch-apple-darwin/release/repotidy")
    done
else
    cargo build --release -p repotidy
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create "${BINARIES[@]}" -output "$APP/Contents/MacOS/RepoTidy"
# Regenerate with: swift scripts/make-icon.swift
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>RepoTidy</string>
    <key>CFBundleDisplayName</key><string>RepoTidy</string>
    <key>CFBundleIdentifier</key><string>dev.repotidy.app</string>
    <key>CFBundleExecutable</key><string>RepoTidy</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>14.4</string>
    <key>NSDocumentsFolderUsageDescription</key><string>RepoTidy tìm thư mục phụ thuộc và thư mục build trong các dự án của bạn để dọn dẹp.</string>
    <key>NSDesktopFolderUsageDescription</key><string>RepoTidy tìm thư mục phụ thuộc và thư mục build trong các dự án của bạn để dọn dẹp.</string>
    <key>NSDownloadsFolderUsageDescription</key><string>RepoTidy tìm thư mục phụ thuộc và thư mục build trong các dự án của bạn để dọn dẹp.</string>
    <key>NSRemovableVolumesUsageDescription</key><string>RepoTidy tìm dự án trên ổ đĩa ngoài để dọn thư mục phụ thuộc và thư mục build.</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

codesign --force --sign - "$APP" >/dev/null 2>&1
echo "Built $APP ($(du -sh "$APP" | cut -f1))"
if [[ "${1:-}" == "--universal" ]]; then
    rm -f release/RepoTidy.zip
    ditto -c -k --keepParent "$APP" release/RepoTidy.zip
    echo "Built release/RepoTidy.zip ($(du -h release/RepoTidy.zip | cut -f1))"
fi
