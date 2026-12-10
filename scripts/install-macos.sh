#!/bin/bash
# Builds SleepGo.app into ~/Applications and adds it to the Dock (once).
# Usage: scripts/install-macos.sh [--no-dock]
set -euo pipefail
cd "$(dirname "$0")/.."

APP="$HOME/Applications/SleepGo.app"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

cargo build --release

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
ICONSET="$WORK/SleepGo.iconset"
mkdir "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/sleepgo.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" assets/sleepgo.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/SleepGo.icns"
cp target/release/sleepgo "$APP/Contents/MacOS/sleepgo"
mkdir -p "$APP/Contents/Resources/licenses"
cp LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.md "$APP/Contents/Resources/licenses/"
cp assets/icons/LICENSE.txt "$APP/Contents/Resources/licenses/IntelliJ-Platform-icons-Apache-2.0.txt"
cp assets/icons/NOTICE.txt "$APP/Contents/Resources/licenses/IntelliJ-Platform-icons-NOTICE.txt"
cp assets/LOGO-NOTICE.txt "$APP/Contents/Resources/licenses/Logo-NOTICE.txt"
cp assets/fonts/*-OFL.txt "$APP/Contents/Resources/licenses/"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>SleepGo</string>
  <key>CFBundleDisplayName</key><string>SleepGo</string>
  <key>CFBundleIdentifier</key><string>dev.sleepgo.ide</string>
  <key>CFBundleExecutable</key><string>sleepgo</string>
  <key>CFBundleIconFile</key><string>SleepGo</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
codesign --force --deep --sign - "$APP" >/dev/null
# Let Finder and the Dock pick up the new icon.
touch "$APP"
echo "Installed $APP"

if [[ "${1:-}" != "--no-dock" ]] && ! defaults read com.apple.dock persistent-apps | grep -q "SleepGo.app"; then
  defaults write com.apple.dock persistent-apps -array-add \
    "<dict><key>tile-data</key><dict><key>file-data</key><dict><key>_CFURLString</key><string>file://${APP}/</string><key>_CFURLStringType</key><integer>15</integer></dict></dict></dict>"
  killall Dock
  echo "Added SleepGo to the Dock"
fi
