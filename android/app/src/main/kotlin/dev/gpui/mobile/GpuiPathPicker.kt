// SPDX-License-Identifier: GPL-3.0-or-later

package dev.gpui.mobile

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Looper
import android.provider.OpenableColumns
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.util.UUID
import java.util.concurrent.CountDownLatch

/**
 * The host for gpui-mobile's Android file prompt. The package and openFiles signature are
 * part of its JNI contract. Adapted from Jason Lee's GpuiPathPicker in gpui-mobile at b5fed30.
 */
class GpuiPathPicker : Activity() {
    private var request: Request? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val token = intent.getStringExtra(REQUEST_TOKEN)
        val current = synchronized(guard) { pending?.takeIf { it.token == token } }
        if (current == null) {
            finish()
            return
        }
        request = current
        if (savedInstanceState != null) return

        val picker = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, current.multiple)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
            startActivityForResult(picker, PICK_FILES)
        } catch (error: Exception) {
            current.complete(failure = error)
            finish()
        }
    }

    @Deprecated("Receives the system document picker's result")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        super.onActivityResult(code, result, data)
        if (code != PICK_FILES) return
        val current = request ?: return
        if (result != RESULT_OK || data == null) {
            current.complete()
            finish()
            return
        }

        val clips = data.clipData
        val uris = if (clips != null) {
            (0 until clips.itemCount).mapNotNull { clips.getItemAt(it).uri }
        } else {
            listOfNotNull(data.data)
        }
        // A provider can download a document on demand. Keep this Activity and its read
        // grants alive until the worker has copied the selection into the app's cache.
        Thread({
            val folders = mutableListOf<File>()
            try {
                val paths = uris.map { uri ->
                    val folder = Files.createTempDirectory(cacheDir.toPath(), "gpui-import-").toFile()
                    folders.add(folder)
                    copyDocument(uri, folder).absolutePath
                }
                if (!current.complete(paths.toTypedArray())) folders.forEach { it.deleteRecursively() }
            } catch (error: Exception) {
                folders.forEach { it.deleteRecursively() }
                current.complete(failure = error)
            } finally {
                runOnUiThread { finish() }
            }
        }, "gpui-file-import").start()
    }

    override fun onDestroy() {
        if (isFinishing) request?.complete()
        super.onDestroy()
    }

    /** Keeps the display name for extension checks and prevents paths outside the cache folder. */
    private fun copyDocument(uri: Uri, folder: File): File {
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
        val safeName = (name?.takeIf { it.isNotEmpty() } ?: uri.lastPathSegment.orEmpty())
            .replace('/', '_').replace('\\', '_').replace('\u0000', '_')
        val file = File(folder, if (safeName in listOf("", ".", "..")) "document" else safeName)
        val stream = contentResolver.openInputStream(uri)
            ?: throw IOException("Cannot read the selected document")
        stream.use { input -> file.outputStream().use { output -> input.copyTo(output) } }
        return file
    }

    private class Request(val multiple: Boolean) {
        val token: String = UUID.randomUUID().toString()
        private val done = CountDownLatch(1)
        private var paths: Array<String>? = null
        private var failure: Exception? = null

        @Synchronized
        fun complete(paths: Array<String>? = null, failure: Exception? = null): Boolean {
            if (done.count == 0L) return false
            this.paths = paths
            this.failure = failure
            done.countDown()
            return true
        }

        fun await(): Array<String>? {
            done.await()
            failure?.let { throw it }
            return paths
        }
    }

    companion object {
        private const val PICK_FILES = 9010
        private const val REQUEST_TOKEN = "dev.gpui.mobile.GpuiPathPicker.request"
        private val guard = Any()
        private var pending: Request? = null

        /** Called by GPUI's picker worker. Android's UI thread must remain free to post its result. */
        @JvmStatic
        fun openFiles(activity: Activity, multiple: Boolean): Array<String>? {
            check(Looper.myLooper() != Looper.getMainLooper()) { "File prompts require a worker thread" }
            val request = Request(multiple)
            synchronized(guard) {
                check(pending == null) { "A file picker is already open" }
                pending = request
            }
            try {
                activity.runOnUiThread {
                    try {
                        check(!activity.isFinishing && !activity.isDestroyed) { "The app window has closed" }
                        activity.startActivity(
                            Intent(activity, GpuiPathPicker::class.java)
                                .putExtra(REQUEST_TOKEN, request.token),
                        )
                    } catch (error: Exception) {
                        request.complete(failure = error)
                    }
                }
                return request.await()
            } finally {
                synchronized(guard) { pending = null }
            }
        }
    }
}
