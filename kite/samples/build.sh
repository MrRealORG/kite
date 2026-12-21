#!/usr/bin/env bash
# Developer-only fixture build using Android build tools 35, JDK and optional ECJ.
set -eu
cd "$(dirname "$0")"
out="${OUT:-$PWD/../core/target/samples}"
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
keytool -genkeypair -keystore "$work/test.jks" -storepass android -keypass android -alias debug -keyalg RSA -dname 'CN=Local Demo' -validity 365 >/dev/null
for app in counter game;do
 mkdir -p "$work/$app/classes"
 base="$work/$app"
 args=()
 if test -d "$app/res";then
  "$TOOLS/aapt2" compile --dir "$app/res" -o "$base/res.zip"
  args+=("$base/res.zip")
 fi
 "$TOOLS/aapt2" link --manifest "$app/AndroidManifest.xml" -I "$ANDROID_JAR" --java "$base" -o "$base/app.apk" "${args[@]}"
 if [ -n "${ECJ:-}" ];then compiler=(java -jar "$ECJ" -8 -proc:none);else compiler=(javac --release 8);fi
 "${compiler[@]}" -cp "$ANDROID_JAR" -d "$base/classes" "$app"/*.java $(find "$base" -name '*.java')
 (cd "$base/classes";zip -q -r "$base/classes.jar" .)
 java -cp "$TOOLS/lib/d8.jar" com.android.tools.r8.D8 --min-api 23 --lib "$ANDROID_JAR" --output "$base" "$base/classes.jar"
 (cd "$base";zip -q app.apk classes.dex)
 java -jar "$TOOLS/lib/apksigner.jar" sign --ks "$work/test.jks" --ks-pass pass:android --out "$out/$app.apk" "$base/app.apk"
 java -jar "$TOOLS/lib/apksigner.jar" verify "$out/$app.apk"
done
