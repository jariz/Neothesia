# Neothesia on Android

The Android app uses the desktop Rust entry point's event loop, Nuon menus,
wgpu renderer and MIDI engine. A `NativeActivity` hosts the window. Android
10 (API 29) is the minimum because `midir` links against AMidi.

## Run on Apple silicon

Start the ARM64 tablet in one terminal:

```sh
~/Library/Android/sdk/emulator/emulator -avd Neothesia_Tablet
```

Once Android has booted, open `neothesia-mobile/android/` in Android Studio and press **Run**,
or install from the repository root in another terminal:

```sh
cd neothesia-mobile/android
./gradlew installDebug
```

With multiple devices connected, select the target in Android Studio.
Open Neothesia from the app drawer after installing with Gradle.

## Files and recordings

Drag a MIDI file from Finder onto the emulator to put it in **Downloads**.
Tap **Select File** in Neothesia and choose a `.mid` or `.midi` file in
Android's file picker. The play button is at the bottom right.

With the built-in synth selected, use **Settings → SoundFont → Select File**
to choose an `.sf2` bank. **Reset** restores the bundled `default.sf2`.
Neothesia keeps private copies of the last song and selected SoundFont so
they reopen offline. Select a file again to import changes to the original.

In **Free Play**, stop recording and tap the save icon to choose a filename
and destination. Cancelling the picker keeps the take available to save again.

## Toolchain for a new machine

Install JDK 21, rustup with stable Rust, and Google's Android SDK command-line
tools. Set `ANDROID_HOME` to the SDK root or set `sdk.dir` in the untracked
`neothesia-mobile/android/local.properties`.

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

For the emulator toolbar's **Back** button to work, set `hw.keyboard=yes`
in `~/.android/avd/Neothesia_Tablet.avd/config.ini` while the emulator is
off. Cold boot the tablet if it has already run with the keyboard disabled.

From `neothesia-mobile/android/`, `./gradlew assembleDebug` produces `app/build/outputs/apk/debug/app-debug.apk`
for ARM64. Use `./gradlew assembleDebug -Pabis=arm64-v8a,x86_64` to include x86_64.
For Rust logs, run `adb logcat -s Neothesia android-activity`.

Desktop builds use `cargo run --release` and don't require the Android SDK.
