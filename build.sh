#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# Build for the native Rust toolchain (Git Bash on Windows).
host=$(rustc -vV | sed -n 's/^host: //p')
arch=${host%%-*}
case "$arch" in
    x86_64) suffix=; mac_arch=x86_64 ;;
    aarch64) suffix=_ARM64; mac_arch=arm64 ;;
    *) echo "Unsupported architecture: $host" >&2; exit 1 ;;
esac

case "$host" in
    *-windows-msvc) output="Goida_AI_Unlocker_Windows${suffix}.exe" ;;
    *-linux-gnu) output="Goida_AI_Unlocker_Linux${suffix}" ;;
    *-apple-darwin) output="Goida_AI_Unlocker_macOS_${mac_arch}.app" ;;
    *) echo "Unsupported toolchain: $host" >&2; exit 1 ;;
esac

unset CARGO_BUILD_TARGET
cargo build --release --locked --target-dir target
mkdir -p dist
bin=target/release/goida-ai-unlocker
case "$output" in
    *.exe) cp "$bin.exe" "dist/$output" ;;
    *.app)
        contents="dist/$output/Contents"
        mkdir -p "$contents/MacOS" "$contents/Resources"
        cp "$bin" "$contents/MacOS/goida-ai-unlocker"
        cp assets/icon.icns "$contents/Resources/"
        version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
        cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>goida-ai-unlocker</string>
  <key>CFBundleIdentifier</key><string>com.avencores.goida-ai-unlocker</string>
  <key>CFBundleName</key><string>Goida AI Unlocker</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
        codesign --force --sign - "dist/$output"
        ;;
    *) cp "$bin" "dist/$output" ;;
esac
echo "Built dist/$output"
