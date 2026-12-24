package com.github.polymeilex.neothesia

import android.app.NativeActivity
import android.content.Intent
import android.graphics.Insets
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.RoundedCorner
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager.LayoutParams
import android.widget.Toast
import android.window.OnBackInvokedDispatcher
import java.io.DataInputStream
import java.io.IOException
import java.nio.file.Files
import java.util.concurrent.CompletableFuture
import java.util.concurrent.atomic.AtomicReference

class NeothesiaActivity : NativeActivity() {
    private companion object {
        const val DOCUMENT_REQUEST = 1
        const val RECORDING_NAME = "freeplay-recording.mid"

        // Rust exports these JNI entry points on NeothesiaActivity itself.
        @JvmStatic external fun requestBack()
        @JvmStatic external fun interruptPlayback()
        @JvmStatic external fun setForeground(foreground: Boolean)
        @JvmStatic external fun requestOpenMidi()
        @JvmStatic external fun updateInsets(
            top: Int, bottom: Int, left: Int, right: Int,
            leftDepth: Int, leftStart: Int, leftEnd: Int,
            rightDepth: Int, rightStart: Int, rightEnd: Int,
            topLeftRadius: Int, topRightRadius: Int,
        )
    }

    private val incomingMidi = AtomicReference<Uri?>()
    private var pendingDocument: CompletableFuture<Uri?>? = null
    private val audioFocus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build()
        )
        .setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener { change ->
            if (change < 0) interruptPlayback()
        }
        .build()

    override fun onCreate(savedInstanceState: Bundle?) {
        // Load through the activity's class loader before the first JNI callback.
        System.loadLibrary("neothesia")
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) {
            openMidi(intent)
        }
        super.onCreate(savedInstanceState)
        window.addFlags(LayoutParams.FLAG_KEEP_SCREEN_ON)
        window.attributes = window.attributes.apply {
            layoutInDisplayCutoutMode = if (Build.VERSION.SDK_INT >= 30) {
                LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            } else {
                LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            reportInsets(insets)
            view.onApplyWindowInsets(insets)
        }
        if (Build.VERSION.SDK_INT >= 33) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT
            ) { requestBack() }
        }
    }

    private fun reportInsets(insets: WindowInsets) {
        // Keep the vertical bounds so a side camera only affects the rows it overlaps.
        val cutout = insets.displayCutout
        val left = cutout?.boundingRectLeft
        val right = cutout?.boundingRectRight
        val curved = if (Build.VERSION.SDK_INT >= 30) cutout?.waterfallInsets else null
        val edges = curved ?: Insets.NONE
        var topLeft = 0
        var topRight = 0
        if (Build.VERSION.SDK_INT >= 31) {
            topLeft = insets.getRoundedCorner(RoundedCorner.POSITION_TOP_LEFT)?.radius ?: 0
            topRight = insets.getRoundedCorner(RoundedCorner.POSITION_TOP_RIGHT)?.radius ?: 0
        }
        updateInsets(
            cutout?.safeInsetTop ?: 0, cutout?.safeInsetBottom ?: 0, edges.left, edges.right,
            cutout?.safeInsetLeft ?: 0, left?.top ?: 0, left?.bottom ?: 0,
            cutout?.safeInsetRight ?: 0, right?.top ?: 0, right?.bottom ?: 0,
            topLeft, topRight,
        )
    }

    @Suppress("DEPRECATION")
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) return

        // The tablet taskbar otherwise covers Nuon's playback controls.
        if (Build.VERSION.SDK_INT >= 30) {
            window.insetsController?.apply {
                systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsets.Type.systemBars())
            }
        } else {
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
        }
    }

    override fun onTopResumedActivityChanged(isTopResumedActivity: Boolean) {
        super.onTopResumedActivityChanged(isTopResumedActivity)
        // A floating MIDI keyboard can own window focus while we remain in the foreground.
        setForeground(isTopResumedActivity)
    }

    override fun onPause() {
        interruptPlayback()
        super.onPause()
    }

    override fun onDestroy() {
        setAudioFocus(false)
        pendingDocument?.complete(null)
        super.onDestroy()
    }

    fun setAudioFocus(active: Boolean) {
        val audio = getSystemService(AudioManager::class.java) ?: return
        if (!active) {
            audio.abandonAudioFocusRequest(audioFocus)
        } else if (audio.requestAudioFocus(audioFocus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            interruptPlayback()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openMidi(intent)
    }

    private fun openMidi(intent: Intent) {
        val uri = intent.data ?: return
        if (intent.action == Intent.ACTION_VIEW && uri.scheme == "content") {
            incomingMidi.set(uri)
            requestOpenMidi()
        }
    }

    fun showError(message: String) {
        runOnUiThread { Toast.makeText(this, message, Toast.LENGTH_LONG).show() }
    }

    // Rust calls this on a worker thread. Only the picker and its result run on the UI thread.
    fun pickDocument(kind: String, recording: ByteArray): String? {
        if (kind == "view") {
            return incomingMidi.getAndSet(null)?.let { importDocument(it, "midi") }
        }
        val picker = if (kind == "recording") {
            Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType("audio/midi")
                .putExtra(Intent.EXTRA_TITLE, RECORDING_NAME)
        } else {
            // Providers often report SoundFonts and even MIDI files as generic binary data.
            Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").apply {
                if (kind == "midi") {
                    putExtra(
                        Intent.EXTRA_MIME_TYPES,
                        arrayOf(
                            "audio/midi", "audio/x-midi", "audio/mid", "audio/sp-midi",
                            "application/x-midi", "application/midi", "application/octet-stream",
                        )
                    )
                }
            }
        }
        val uri = selectDocument(picker.addCategory(Intent.CATEGORY_OPENABLE)) ?: return null
        if (kind != "recording") return importDocument(uri, kind)

        val output = contentResolver.openOutputStream(uri)
            ?: throw IOException("Cannot open recording destination")
        output.use { it.write(recording) }
        return displayName(uri, RECORDING_NAME)
    }

    private fun selectDocument(picker: Intent): Uri? {
        val result = CompletableFuture<Uri?>()
        runOnUiThread {
            if (isFinishing || isDestroyed || pendingDocument != null) {
                result.complete(null)
                return@runOnUiThread
            }
            pendingDocument = result
            try {
                startActivityForResult(picker, DOCUMENT_REQUEST)
            } catch (error: RuntimeException) {
                pendingDocument = null
                result.completeExceptionally(error)
            }
        }
        return result.get()
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == DOCUMENT_REQUEST) {
            pendingDocument?.complete(if (resultCode == RESULT_OK) data?.data else null)
            pendingDocument = null
        }
    }

    private fun importDocument(uri: Uri, kind: String): String {
        val name = displayName(uri, if (kind == "midi") "song.mid" else "soundfont.sf2")
        val source = contentResolver.openInputStream(uri) ?: throw IOException("Cannot open selected file")
        return DataInputStream(source.buffered()).use { input ->
            // Reject unrelated documents before copying a potentially large stream.
            input.mark(12)
            val header = input.readInt()
            if (kind == "midi") {
                if (header != 0x4d546864) throw IOException("Expected MIDI header MThd")
            } else {
                input.readInt() // RIFF size
                if (header != 0x52494646 || input.readInt() != 0x7366626b) {
                    throw IOException("Expected RIFF SoundFont bank")
                }
            }
            input.reset()
            val root = Files.createDirectories(filesDir.toPath().resolve("imports").resolve(kind))
            val file = Files.createTempDirectory(root, "import-").resolve(name)
            Files.copy(input, file)
            file.toString()
        }
    }

    private fun displayName(uri: Uri, fallback: String): String {
        try {
            val columns = arrayOf(OpenableColumns.DISPLAY_NAME)
            contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    // A provider can supply a filename, never a path.
                    val name = cursor.getString(0)
                    if (!name.isNullOrEmpty() && '/' !in name && name != "." && name != "..") {
                        return name
                    }
                }
            }
        } catch (_: RuntimeException) {
            // Some providers support streams but no metadata.
        }
        return fallback
    }
}
