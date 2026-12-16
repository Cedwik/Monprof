#!/usr/bin/env bash
# Fabrique l'APK de MonProf (lancé par GitHub Actions). Besoin : Android SDK et NDK, kotlinc, Rust avec la cible aarch64-linux-android.
# Signature : seulement si KS_FILE et KS_PASS sont donnés par l'environnement (la clé n'est jamais dans le dépôt, il est public).
set -euo pipefail
VC=4; VN=0.4
cd "$(dirname "$0")"
SDK=${ANDROID_HOME:?ANDROID_HOME manquant}
NDK=${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_HOME:?NDK manquant}}
BT=$(ls -d "$SDK"/build-tools/*/ | sort -V | tail -1)
PLAT="$SDK/platforms/android-34/android.jar"
[ -f "$PLAT" ] || PLAT=$(ls "$SDK"/platforms/android-*/android.jar | sort -V | tail -1)
DATE=${MP_DATE:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}
rm -rf build out && mkdir -p build/gen build/dex build/natif/lib/arm64-v8a build/assets/web out

echo "1/5 Cœur Rust (arm64)"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang"
# la bibliothèque de chiffrement (ring, pour le HTTPS) se compile avec le compilateur C du NDK
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
(cd rust && cargo build --release --locked --target aarch64-linux-android)
cp rust/target/aarch64-linux-android/release/libmonprof.so build/natif/lib/arm64-v8a/

echo "2/5 Pages (les mêmes que le site)"
cp ../web/app.css ../web/app.js ../web/icone-192.png ../web/favicon.png build/assets/web/
sed -e 's/?v=__V__//g' -e "s/__V__/$VN/g" -e "s/__MAJ__/$DATE/g" -e '/manifest.webmanifest/d' ../web/index.html > build/assets/web/index.html

echo "3/5 Ressources"
"$BT/aapt2" compile --dir app/res -o build/res.zip
"$BT/aapt2" link -o build/base.apk -I "$PLAT" --manifest app/AndroidManifest.xml -A build/assets \
  --min-sdk-version 29 --target-sdk-version 34 --version-code $VC --version-name $VN build/res.zip

echo "4/5 Interface Kotlin"
cat > build/gen/BuildInfo.kt <<K
package com.monprof.app

object BuildInfo {
    const val VERSION = "$VN"
    const val DATE = "$DATE"
}
K
kotlinc app/src build/gen -classpath "$PLAT" -jvm-target 17 -no-reflect -include-runtime -d build/classes.jar
"$BT/d8" --release --min-api 29 --lib "$PLAT" --output build/dex build/classes.jar

echo "5/5 Assemblage"
cp build/base.apk build/brut.apk
(cd build/dex && zip -q ../brut.apk classes.dex)
(cd build/natif && zip -q ../brut.apk lib/arm64-v8a/libmonprof.so)
"$BT/zipalign" -f 4 build/brut.apk "out/MonProf-$VN-non-signe.apk"
if [ -n "${KS_FILE:-}" ] && [ -n "${KS_PASS:-}" ]; then
  "$BT/apksigner" sign --ks "$KS_FILE" --ks-pass env:KS_PASS --out "out/MonProf-$VN.apk" "out/MonProf-$VN-non-signe.apk"
  rm "out/MonProf-$VN-non-signe.apk"
fi
cp "$BT/lib/apksigner.jar" out/apksigner.jar
ls -la out
