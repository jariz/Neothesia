# Neothesia on Android

The Android app uses the desktop Rust entry point's event loop, Nuon menus,
wgpu renderer and MIDI engine. A `NativeActivity` hosts the window. Android
10 (API 29) is the minimum because `midir` links against AMidi.

## Run on Apple silicon

Start the ARM64 tablet in one terminal:

```sh
~/Library/Android/sdk/emulator/emulator -avd Neothesia_Tablet -no-audio
```

Once Android has booted, open `android/` in Android Studio and press **Run**,
or install from the repository root in another terminal:

```sh
cd android
./gradlew installDebug
```

Open Neothesia from the app drawer. Tap **Load demo MIDI**, then the play
button at the bottom right. The demo
uses `test.mid` and `default.sf2` from the repository. Recordings go to
app-private storage. The Android document picker and external MIDI device
testing are still pending.

`-no-audio` works around a CoreAudio hang on macOS with Emulator 37.3.10.
Omit it for sound on unaffected hosts. It has no effect on the APK.
With multiple devices connected, select the target in Android Studio.

## Toolchain for a new machine

Install JDK 21, rustup with stable Rust, and Google's Android SDK command-line
tools. Set `ANDROID_HOME` to the SDK root or set `sdk.dir` in the untracked
`android/local.properties`.

```sh
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export PATH="$HOME/.cargo/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
sdkmanager platform-tools 'platforms;android-36' 'build-tools;36.0.0' 'ndk;29.0.14206865'
```

To create the emulator on Apple silicon:

```sh
sdkmanager emulator 'system-images;android-36;default;arm64-v8a'
avdmanager create avd -n Neothesia_Tablet -d pixel_tablet -k 'system-images;android-36;default;arm64-v8a'
```

From `android/`, `./gradlew assembleDebug` produces `app/build/outputs/apk/debug/app-debug.apk`
for ARM64. Use `./gradlew assembleDebug -Pabis=arm64-v8a,x86_64` to include x86_64.
For Rust logs, run `adb logcat -s Neothesia android-activity`.

Desktop builds use `cargo run --release` and don't require the Android SDK.
