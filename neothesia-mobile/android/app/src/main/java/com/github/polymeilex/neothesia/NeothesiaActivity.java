package com.github.polymeilex.neothesia;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Insets;
import android.graphics.Rect;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.view.DisplayCutout;
import android.view.RoundedCorner;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.window.OnBackInvokedDispatcher;
import android.widget.Toast;

import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.atomic.AtomicReference;

public final class NeothesiaActivity extends NativeActivity {
    private static native void requestBack();
    private static native void interruptPlayback();
    private static native void setForeground(boolean foreground);
    private static native void requestOpenMidi();
    private static native void updateInsets(int top, int bottom, int left, int right,
            int leftDepth, int leftStart, int leftEnd, int rightDepth, int rightStart, int rightEnd,
            int topLeftRadius, int topRightRadius);
    private final AtomicReference<Uri> incomingMidi = new AtomicReference<>();
    private final AudioFocusRequest audioFocus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(new AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setWillPauseWhenDucked(true)
            .setOnAudioFocusChangeListener(change -> {
                if (change < 0) interruptPlayback();
            }).build();

    @Override
    protected void onCreate(Bundle state) {
        // NativeActivity loads the library for the NDK. JNI also needs it
        // associated with this class loader to resolve our callbacks.
        System.loadLibrary("neothesia");
        if (state == null && (getIntent().getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) {
            openMidi(getIntent());
        }
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        WindowManager.LayoutParams params = getWindow().getAttributes();
        params.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30
                ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        getWindow().setAttributes(params);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            reportInsets(insets);
            return view.onApplyWindowInsets(insets);
        });
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, NeothesiaActivity::requestBack);
        }
    }

    // Keep the side cutouts' vertical bounds: a camera halfway down the display
    // shouldn't take space away from either the piano or the playback buttons.
    private static void reportInsets(WindowInsets insets) {
        DisplayCutout cutout = insets.getDisplayCutout();
        Rect left = cutout == null ? new Rect() : cutout.getBoundingRectLeft();
        Rect right = cutout == null ? new Rect() : cutout.getBoundingRectRight();
        Insets curved = cutout != null && Build.VERSION.SDK_INT >= 30
                ? cutout.getWaterfallInsets() : Insets.NONE;
        int topLeft = 0, topRight = 0;
        if (Build.VERSION.SDK_INT >= 31) {
            RoundedCorner l = insets.getRoundedCorner(RoundedCorner.POSITION_TOP_LEFT);
            RoundedCorner r = insets.getRoundedCorner(RoundedCorner.POSITION_TOP_RIGHT);
            if (l != null) topLeft = l.getRadius();
            if (r != null) topRight = r.getRadius();
        }
        updateInsets(cutout == null ? 0 : cutout.getSafeInsetTop(),
                cutout == null ? 0 : cutout.getSafeInsetBottom(), curved.left, curved.right,
                cutout == null ? 0 : cutout.getSafeInsetLeft(), left.top, left.bottom,
                cutout == null ? 0 : cutout.getSafeInsetRight(), right.top, right.bottom,
                topLeft, topRight);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        openMidi(intent);
    }

    private void openMidi(Intent intent) {
        Uri uri = intent.getData();
        if (Intent.ACTION_VIEW.equals(intent.getAction()) && uri != null
                && "content".equals(uri.getScheme())) {
            incomingMidi.set(uri);
            requestOpenMidi();
        }
    }

    @Override
    public void onTopResumedActivityChanged(boolean topResumed) {
        super.onTopResumedActivityChanged(topResumed);
        // A floating MIDI keyboard can own window focus while we remain the foreground activity.
        setForeground(topResumed);
    }

    @Override
    protected void onPause() {
        interruptPlayback();
        super.onPause();
    }

    // Called from Rust only when entering or leaving active practice.
    public void setAudioFocus(boolean active) {
        AudioManager audio = getSystemService(AudioManager.class);
        if (active) {
            if (audio.requestAudioFocus(audioFocus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
                interruptPlayback();
            }
        } else {
            audio.abandonAudioFocusRequest(audioFocus);
        }
    }

    private static final int DOCUMENT_REQUEST = 1;
    private CompletableFuture<Uri> pendingDocument;

    public void showError(String message) {
        runOnUiThread(() -> Toast.makeText(this, message, Toast.LENGTH_LONG).show());
    }

    // Called via JNI on a Rust worker. Only the activity launch and result run on the UI thread.
    public String pickDocument(String kind, byte[] recording) throws Exception {
        if (kind.equals("view")) {
            Uri uri = incomingMidi.getAndSet(null);
            return uri == null ? null : importDocument(uri, "midi");
        }
        Intent intent;
        if (kind.equals("recording")) {
            intent = new Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .setType("audio/midi")
                    .putExtra(Intent.EXTRA_TITLE, "freeplay-recording.mid");
        } else {
            // Providers often report SoundFonts and even MIDI files as generic binary data.
            intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*");
            if (kind.equals("midi")) {
                intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{
                        "audio/midi", "audio/x-midi", "audio/mid", "audio/sp-midi",
                        "application/x-midi", "application/midi", "application/octet-stream"});
            }
        }
        Uri uri = selectDocument(intent.addCategory(Intent.CATEGORY_OPENABLE));
        if (uri == null) return null;
        if (kind.equals("recording")) {
            try (OutputStream out = getContentResolver().openOutputStream(uri)) {
                if (out == null) throw new IOException("Cannot open recording destination");
                out.write(recording);
            }
            return displayName(uri, "freeplay-recording.mid");
        }
        return importDocument(uri, kind);
    }

    private Uri selectDocument(Intent intent) throws Exception {
        CompletableFuture<Uri> result = new CompletableFuture<>();
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed() || pendingDocument != null) {
                result.complete(null);
                return;
            }
            pendingDocument = result;
            try {
                startActivityForResult(intent, DOCUMENT_REQUEST);
            } catch (RuntimeException error) {
                pendingDocument = null;
                result.completeExceptionally(error);
            }
        });

        return result.get();
    }

    private String importDocument(Uri uri, String kind) throws IOException {
        // Keep the original display name, but never let a provider choose a path.
        String name = displayName(uri, kind.equals("midi") ? "song.mid" : "soundfont.sf2");
        InputStream source = getContentResolver().openInputStream(uri);
        if (source == null) throw new IOException("Cannot open selected file");
        try (DataInputStream in = new DataInputStream(new BufferedInputStream(source))) {
            // Reject unrelated documents before copying a potentially large stream.
            in.mark(12);
            int header = in.readInt();
            if (kind.equals("midi")) {
                if (header != 0x4d546864) throw new IOException("Expected MIDI header MThd");
            } else {
                in.readInt(); // RIFF size
                if (header != 0x52494646 || in.readInt() != 0x7366626b) {
                    throw new IOException("Expected RIFF SoundFont bank");
                }
            }
            in.reset();
            Path root = getFilesDir().toPath().resolve("imports").resolve(kind);
            Files.createDirectories(root);
            Path file = Files.createTempDirectory(root, "import-").resolve(name);
            Files.copy(in, file);
            return file.toString();
        }
    }

    private String displayName(Uri uri, String fallback) {
        try (Cursor cursor = getContentResolver().query(uri,
                new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                String name = cursor.getString(0);
                if (name != null && !name.isEmpty() && !name.contains("/")
                        && !name.equals(".") && !name.equals("..")) return name;
            }
        } catch (RuntimeException ignored) {
            // Some providers support streams but no metadata.
        }
        return fallback;
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == DOCUMENT_REQUEST && pendingDocument != null) {
            pendingDocument.complete(resultCode == RESULT_OK && data != null ? data.getData() : null);
            pendingDocument = null;
        }
    }

    @Override
    protected void onDestroy() {
        setAudioFocus(false);
        if (pendingDocument != null) pendingDocument.complete(null);
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (!focused) return;

        // The tablet taskbar otherwise covers Nuon's playback controls.
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            controller.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            controller.hide(WindowInsets.Type.systemBars());
        } else {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    | View.SYSTEM_UI_FLAG_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION);
        }
    }
}
