#!/bin/sh
# Builds Deskwing.ipa, left unsigned for Sideloadly to sign. Needs macOS.
set -eu
cd "$(dirname "$0")"
xcodegen generate
xcodebuild build -project Deskwing.xcodeproj -scheme Deskwing \
  -configuration Release -destination 'generic/platform=iOS' \
  -derivedDataPath build CODE_SIGNING_ALLOWED=NO
rm -rf build/Payload Deskwing.ipa
mkdir build/Payload
cp -R build/Build/Products/Release-iphoneos/Deskwing.app build/Payload/
cd build
zip -qry ../Deskwing.ipa Payload
