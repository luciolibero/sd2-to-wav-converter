#!/bin/zsh
set -e

PROJECT_DIR="${0:A:h}"
APP_BUNDLE="$PROJECT_DIR/SD2 to WAV Converter.app"
CONTENTS_DIR="$APP_BUNDLE/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

echo "🔨 Compilazione di SD2 to WAV Converter — CQLab (IT/EN)..."

mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"
cp "$PROJECT_DIR/Info.plist" "$CONTENTS_DIR/Info.plist"

SWIFT_SOURCES=(
    "$PROJECT_DIR/Sources/SD2Core.swift"
    "$PROJECT_DIR/Sources/Localization.swift"
    "$PROJECT_DIR/Sources/AudioPreviewPlayer.swift"
    "$PROJECT_DIR/Sources/AppViewModel.swift"
    "$PROJECT_DIR/Sources/ContentView.swift"
    "$PROJECT_DIR/Sources/AppMain.swift"
)

COMMON_FLAGS=(
    -O
    -framework SwiftUI
    -framework AppKit
    -framework AVFoundation
    -framework UniformTypeIdentifiers
)

swiftc -target arm64-apple-macos13.0 "${COMMON_FLAGS[@]}" "${SWIFT_SOURCES[@]}" -o "$MACOS_DIR/SD2ToWAVConverter-arm64"
swiftc -target x86_64-apple-macos13.0 "${COMMON_FLAGS[@]}" "${SWIFT_SOURCES[@]}" -o "$MACOS_DIR/SD2ToWAVConverter-x86_64"
lipo -create -output "$MACOS_DIR/SD2ToWAVConverter" \
    "$MACOS_DIR/SD2ToWAVConverter-arm64" \
    "$MACOS_DIR/SD2ToWAVConverter-x86_64"
rm -f "$MACOS_DIR/SD2ToWAVConverter-arm64" "$MACOS_DIR/SD2ToWAVConverter-x86_64"

codesign --force --deep --sign - "$APP_BUNDLE"
codesign --verify --deep --strict "$APP_BUNDLE"
file "$MACOS_DIR/SD2ToWAVConverter"

ln -sf "$MACOS_DIR/SD2ToWAVConverter" "$PROJECT_DIR/sd2wav"

# Creazione pacchetto ZIP pronto per il download / GitHub Releases
mkdir -p "$PROJECT_DIR/dist"
rm -f "$PROJECT_DIR/dist/SD2-to-WAV-Converter-macOS.zip"
ditto -c -k --sequesterRsrc --keepParent "$APP_BUNDLE" "$PROJECT_DIR/dist/SD2-to-WAV-Converter-macOS.zip"

echo "✅ Compilazione completata!"
echo "📦 Applicazione: $APP_BUNDLE"
echo "🗜️  Pacchetto ZIP per GitHub Release: $PROJECT_DIR/dist/SD2-to-WAV-Converter-macOS.zip"
echo "💻 Eseguibile CLI: $PROJECT_DIR/sd2wav"
