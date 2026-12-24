package com.github.polymeilex.neothesia;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.window.OnBackInvokedDispatcher;

import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;

public final class NeothesiaActivity extends NativeActivity {
    private static native void requestBack();

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 33) {
            // NativeActivity loads the library for the NDK, but JNI also needs it
            // associated with this class loader to resolve requestBack.
            System.loadLibrary("neothesia");
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, NeothesiaActivity::requestBack);
        }
    }

    private static final int DOCUMENT_REQUEST = 1;
    private CompletableFuture<Uri> pendingDocument;

    // Called via JNI on a Rust worker. Only the activity launch and result run on the UI thread.
    public String pickDocument(String kind, byte[] recording) throws Exception {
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
