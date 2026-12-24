# Neothesia on Android

Practice piano on Android 10 or later using the multitouch keyboard or a
connected MIDI instrument.

- **Practice:** Open a `.mid` or `.midi` file from Neothesia or Android's
  Files app. Choose which tracks to play, adjust the speed, or loop a passage.
  Tap the falling notes to show or hide the timeline.
- **MIDI input and output:** Choose an input and an output independently in
  Settings. Play along on a digital piano, send playback to it, or connect
  to other MIDI apps.
- **SoundFonts:** Use the built-in synth with the bundled sounds or select
  a custom `.sf2` file. Neothesia keeps the last song and SoundFont available
  offline.
- **Free Play:** Record a performance, listen back, and save it as a MIDI file.

## Install a debug build

Run these commands from the repository root to install Neothesia on all
compatible devices connected to ADB, including running emulators.

```sh
cd neothesia-mobile/android
./gradlew installDebug
```
