package app.sonora.host

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import java.io.File

/**
 * Lets the user choose a music folder with the system's picker, then asks for the permission to
 * read it, and lets them choose where to save a file. Everything here runs on the main thread,
 * except [writeDocument].
 *
 * The local library reads files by path, so only a folder in internal storage is accepted. A
 * cloud drive has no paths, and those of a memory card are untested.
 */
internal object PickerHost {
    private const val FOLDER_REQUEST = 1
    private const val PERMISSION_REQUEST = 2
    private const val DOCUMENT_REQUEST = 3

    /** The system's provider of storage folders, and how it names those in internal storage. */
    private const val STORAGE = "com.android.externalstorage.documents"
    private const val INTERNAL = "primary:"

    private val main = Handler(Looper.getMainLooper())

    /** What lets the app read music files that other apps saved. */
    private val permission = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        Manifest.permission.READ_MEDIA_AUDIO
    } else {
        Manifest.permission.READ_EXTERNAL_STORAGE
    }

    /** The path of the chosen folder, while the permission prompt is open. */
    private var chosen: String? = null

    /** Opens the picker, on the Music folder where the system has one. */
    @JvmStatic
    fun pickFolder() {
        main.post {
            val music = INTERNAL + Environment.DIRECTORY_MUSIC
            val picker = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).putExtra(
                DocumentsContract.EXTRA_INITIAL_URI,
                DocumentsContract.buildDocumentUri(STORAGE, music),
            )
            try {
                val activity = checkNotNull(ActivityBridge.current?.get()) { "the app has no window" }
                activity.startActivityForResult(picker, FOLDER_REQUEST)
            } catch (error: Exception) {
                nativeFolder("failed", error.toString())
            }
        }
    }

    /** Opens the system's save dialog for a new file named `name`. */
    @JvmStatic
    fun pickDocument(name: String) {
        main.post {
            // The name keeps its ending only when Android knows no other one for the type.
            val picker = Intent(Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/octet-stream")
                .putExtra(Intent.EXTRA_TITLE, name)
            try {
                val activity = checkNotNull(ActivityBridge.current?.get()) { "the app has no window" }
                activity.startActivityForResult(picker, DOCUMENT_REQUEST)
            } catch (error: Exception) {
                nativeDocument("failed", error.toString())
            }
        }
    }

    /** Fills the file at `document` and answers what went wrong, or nothing. */
    @JvmStatic
    fun writeDocument(document: String, data: ByteArray): String = try {
        val resolver = checkNotNull(ActivityBridge.current?.get()) { "the app has no window" }
            .contentResolver
        val output = checkNotNull(resolver.openOutputStream(Uri.parse(document), "wt")) {
            "the file cannot be opened"
        }
        output.use { it.write(data) }
        ""
    } catch (error: Exception) {
        error.toString()
    }

    /** The picker closed, without `data` when the user backed out. */
    fun onActivityResult(activity: Activity, request: Int, data: Intent?) {
        if (request == DOCUMENT_REQUEST) {
            val document = data?.data ?: return nativeDocument("cancelled", "")
            return nativeDocument("chosen", document.toString())
        }
        if (request != FOLDER_REQUEST) return
        val folder = data?.data ?: return nativeFolder("cancelled", "")
        val path = path(folder) ?: return nativeFolder("unreachable", "")
        // Songs are read by path, with the permission below. This grant lasts across restarts for
        // what that permission leaves out, such as covers beside the songs. Nothing reads them yet.
        if (data.flags and Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION != 0) {
            val read = Intent.FLAG_GRANT_READ_URI_PERMISSION
            activity.contentResolver.takePersistableUriPermission(folder, read)
        }
        if (activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) {
            return nativeFolder("chosen", path)
        }
        chosen = path
        activity.requestPermissions(arrayOf(permission), PERMISSION_REQUEST)
    }

    /** The user answered the permission prompt, or refused it before and Android did not ask. */
    fun onPermissionResult(activity: Activity, request: Int) {
        if (request != PERMISSION_REQUEST) return
        val path = chosen ?: return
        chosen = null
        when (activity.checkSelfPermission(permission)) {
            PackageManager.PERMISSION_GRANTED -> nativeFolder("chosen", path)
            else -> nativeFolder("denied", "")
        }
    }

    /** The path of a folder in internal storage, and `null` for one that is anywhere else. */
    @Suppress("DEPRECATION")
    private fun path(folder: Uri): String? {
        if (folder.authority != STORAGE) return null
        val document = DocumentsContract.getTreeDocumentId(folder)
        if (!document.startsWith(INTERNAL)) return null
        val storage = Environment.getExternalStorageDirectory()
        return File(storage, document.removePrefix(INTERNAL)).path
    }

    /** Answers the request with an outcome, and the chosen path or what went wrong. */
    @JvmStatic
    private external fun nativeFolder(outcome: String, detail: String)

    /** Answers the save dialog with an outcome, and the file's address or what went wrong. */
    @JvmStatic
    private external fun nativeDocument(outcome: String, detail: String)
}
