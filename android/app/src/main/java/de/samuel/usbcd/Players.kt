package de.samuel.usbcd

import android.content.ComponentName
import android.content.Context
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.service.notification.NotificationListenerService
import org.json.JSONArray
import org.json.JSONObject

/**
 * Android shows the players of other apps only to an app that may read notifications. This is
 * the switch for that in its settings; the notifications themselves are not looked at.
 */
class PlayerAccess : NotificationListenerService()

/** What plays on the tablet and what comes next, for the block "Phone queue". */
class Players(private val context: Context) {
    /** null: the switch is off */
    private fun all(): List<MediaController>? = try {
        context.getSystemService(MediaSessionManager::class.java)?.getActiveSessions(ComponentName(context, PlayerAccess::class.java))
    } catch (_: SecurityException) {
        null
    }

    /** The one that plays, otherwise the first with something to show. */
    private fun current(list: List<MediaController>) =
        list.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PLAYING } ?: list.firstOrNull { it.metadata != null }

    fun queue(): String {
        val c = current(all() ?: return "null") ?: return """{"none":true}"""
        val m = c.metadata
        val active = c.playbackState?.activeQueueItemId ?: -1L
        val items = c.queue.orEmpty()
        // long lists: the playing track and what is around it
        val at = items.indexOfFirst { it.queueId == active }.coerceAtLeast(0)
        val shown = items.drop((at - BEFORE).coerceAtLeast(0)).take(MOST)
        return JSONObject()
            .put("app", appName(c.packageName))
            .put("title", m?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty())
            .put("artist", m?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty())
            .put("playing", c.playbackState?.state == PlaybackState.STATE_PLAYING)
            .put("queueTitle", c.queueTitle?.toString().orEmpty())
            .put("active", if (active == -1L) JSONObject.NULL else active.toString())
            .put("items", JSONArray(shown.map {
                JSONObject().put("id", it.queueId.toString()).put("title", it.description.title?.toString().orEmpty())
                    .put("artist", it.description.subtitle?.toString().orEmpty())
            })).toString()
    }

    fun play(id: String?): Boolean {
        val n = id?.toLongOrNull() ?: return false
        val c = current(all() ?: return false) ?: return false
        if (c.queue.orEmpty().none { it.queueId == n }) return false
        c.transportControls.skipToQueueItem(n)
        return true
    }

    private fun appName(pkg: String): String = try {
        val pm = context.packageManager
        pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString()
    } catch (_: Exception) {
        "" // an app without an icon of its own: Android hides its name
    }

    private companion object {
        const val BEFORE = 20
        const val MOST = 200
    }
}