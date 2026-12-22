#!/bin/sh
# Builds Seetun.app and Seetun-macos-arm64.dmg from target/release/seetun.
# Run on macOS from the repository root:  packaging/macos/make-app.sh 0.4.0
set -eu
version="${1:?usage: make-app.sh VERSION}"
out="target/macos"
app="$out/Seetun.app"
rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/seetun "$app/Contents/MacOS/seetun"

# Icon. Seetun.icon is made in Icon Composer (light, dark and tinted looks);
# actool turns it into Assets.car for current macOS and an .icns for older ones.
# Without Xcode 26 the tools are missing, so a plain .icns is made instead.
icon_name="AppIcon"
xcodebuild -version >&2 || true
mkdir -p "$out/actool"
xcrun actool packaging/macos/Seetun.icon --compile "$out/actool" --platform macosx \
    --minimum-deployment-target 12.0 --app-icon Seetun --target-device mac \
    --output-format human-readable-text \
    --output-partial-info-plist "$out/partial.plist" >&2 || true
ls -R "$out/actool" >&2 || true
if [ -f "$out/actool/Assets.car" ]; then
    cp "$out/actool/Assets.car" "$app/Contents/Resources/"
    [ -f "$out/actool/Seetun.icns" ] && cp "$out/actool/Seetun.icns" "$app/Contents/Resources/Seetun.icns"
    icon_name="Seetun"
    echo "icon: built from Seetun.icon"
else
    echo "icon: actool could not build Seetun.icon, using the flat picture" >&2
    set="$out/AppIcon.iconset"
    mkdir -p "$set"
    for size in 16 32 128 256 512; do
        sips -z $size $size packaging/macos/icon-1024.png --out "$set/icon_${size}x${size}.png" >/dev/null
        double=$((size * 2))
        sips -z $double $double packaging/macos/icon-1024.png --out "$set/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$set" -o "$app/Contents/Resources/AppIcon.icns"
fi

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Seetun</string>
<key>CFBundleDisplayName</key><string>Seetun</string>
<key>CFBundleIdentifier</key><string>app.seetun</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleExecutable</key><string>seetun</string>
<key>CFBundleIconFile</key><string>$icon_name</string>
<key>CFBundleIconName</key><string>$icon_name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
</dict></plist>
PLIST

# Without a developer certificate the app gets an ad-hoc signature, which
# Apple silicon requires to run at all.
codesign --force --deep --sign - "$app"

# Disk image with the app and a shortcut to Applications.
stage="$out/dmg"
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "Seetun" -srcfolder "$stage" -ov -format UDZO "$out/Seetun-macos-arm64.dmg" >/dev/null
# The checksum the app verifies before it updates itself; goes in the release too.
(cd "$out" && shasum -a 256 Seetun-macos-arm64.dmg > Seetun-macos-arm64.dmg.sha256)
echo "$out/Seetun-macos-arm64.dmg"
