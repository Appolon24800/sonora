package app.sonora.host

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.util.Log
import android.util.Patterns
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.util.concurrent.Executors

/** Shares links with other apps, and opens the music and links they share with this one. */
internal object ShareHost {
    private const val TAG = "sonora"

    /** The most a shared song may take. The copy lives in the cache, which Android can clear. */
    private const val LIMIT = 1024L * 1024 * 1024
    private const val AUDIO = "audio/"
    private val main = Handler(Looper.getMainLooper())

    /** One thread, so songs shared together reach the queue in their order. */
    private val copier = Executors.newSingleThreadExecutor()

    /** Opens the system's share sheet with `link`. */
    @JvmStatic
    fun shareLink(link: String) {
        main.post {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, link)
            try {
                ActivityBridge.current?.get()?.startActivity(Intent.createChooser(send, null))
            } catch (error: Exception) {
                Log.w(TAG, "share: cannot open the share sheet: ${error.javaClass.simpleName}")
            }
        }
    }

    /** Passes what another app opened or shared to `open`, as a link or the path of a song. */
    fun receive(context: Context, intent: Intent, open: (String) -> Unit) {
        when (intent.action) {
            Intent.ACTION_VIEW -> {
                val uri = intent.data ?: return
                when (uri.scheme) {
                    ContentResolver.SCHEME_CONTENT -> openSongs(context, listOf(uri), open)
                    else -> open(uri.toString())
                }
            }
            Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> {
                val songs = streams(intent)
                when {
                    songs.isNotEmpty() -> openSongs(context, songs, open)
                    else -> open(link(intent.getStringExtra(Intent.EXTRA_TEXT).orEmpty()))
                }
            }
        }
    }

    /**
     * The first link in `text`, since apps put a title around the one they share. It goes through
     * Sonora's own link, which says so when no service knows the address.
     */
    private fun link(text: String): String {
        val matcher = Patterns.WEB_URL.matcher(text)
        val found = generateSequence { if (matcher.find()) matcher.group() else null }
            .firstOrNull { it.startsWith("http://", true) || it.startsWith("https://", true) }
        // Without an address Sonora's link would only open the app, and the text would vanish.
        return "sonora://open?url=" + Uri.encode(found ?: text.ifBlank { "-" })
    }

    @Suppress("DEPRECATION")
    private fun streams(intent: Intent): List<Uri> {
        val clip = intent.clipData
        val uris = when {
            clip != null -> (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
            intent.action == Intent.ACTION_SEND_MULTIPLE ->
                intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
        }
        return uris.filter { it.scheme == ContentResolver.SCHEME_CONTENT }.distinct()
    }

    /** The player reads songs by path, so each one is copied first, away from the main thread. */
    private fun openSongs(context: Context, songs: List<Uri>, open: (String) -> Unit) {
        val app = context.applicationContext
        copier.execute {
            for (song in songs) {
                try {
                    val type = app.contentResolver.getType(song)
                    if (type?.startsWith(AUDIO) != true) throw IOException("not music")
                    open(copy(app, song).path)
                } catch (error: Exception) {
                    Log.w(TAG, "share: cannot read a song: ${error.javaClass.simpleName}")
                    // Nothing is there, so the player says which song it could not open.
                    open(File(opened(app), song.lastPathSegment.orEmpty().substringAfterLast('/')).path)
                }
            }
        }
    }

    private fun opened(app: Context) = File(app.cacheDir, "opened").apply { mkdirs() }

    /** Keeps the song's own name, which the player reads its format and missing title from. */
    private fun copy(app: Context, song: Uri): File {
        val resolver = app.contentResolver
        val given = resolver.query(song, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
        val name = given.orEmpty().map { if (it == '/' || it.isISOControl()) '_' else it }
            .joinToString("").takeLast(80).trim('.', ' ').ifEmpty { "song" }
        val folder = Files.createTempDirectory(opened(app).toPath(), "song-").toFile()
        val file = File(folder, name)
        try {
            val input = resolver.openInputStream(song) ?: throw IOException("no data")
            input.use { source ->
                file.outputStream().use { target ->
                    val buffer = ByteArray(1 shl 16)
                    var total = 0L
                    while (true) {
                        val count = source.read(buffer)
                        if (count < 0) break
                        total += count
                        if (total > LIMIT) throw IOException("too large")
                        target.write(buffer, 0, count)
                    }
                }
            }
        } catch (error: Exception) {
            folder.deleteRecursively()
            throw error
        }
        return file
    }
}
