package de.samuel.usbcd

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket

/** After sleep the old sound connection may hang for good; the next one must not wait for it. */
class SoundTakeoverTest {
    private val key = ByteArray(32) { 1 }
    private val ports = List(2) { ServerSocket(0) }.map { s -> s.use { it.localPort } }

    private fun connect(): Socket {
        var last: Exception? = null
        repeat(50) {
            try {
                return Socket().apply {
                    connect(InetSocketAddress("127.0.0.1", ports[1]), 1000)
                    soTimeout = 2000
                }
            } catch (e: Exception) {
                last = e
                Thread.sleep(50)
            }
        }
        throw last!!
    }

    private fun signIn(s: Socket) {
        val inp = DataInputStream(s.getInputStream())
        val (type, len) = Proto.readHeader(inp)
        assertEquals(Proto.T_CHALLENGE, type)
        val na = ByteArray(len).also { inp.readFully(it) }
        val np = ByteArray(32) { 3 }
        Proto.writeFrame(DataOutputStream(s.getOutputStream()), Proto.T_AUTH, np + Auth.mac(key, "USBCD1 pc", na, np))
        val (ok, n) = Proto.readHeader(inp)
        assertEquals(Proto.T_AUTH_OK, ok)
        inp.readFully(ByteArray(n))
    }

    @Test
    fun `a new sound connection takes the place of one that hangs`() {
        Auth.set("01".repeat(32))
        val server = StreamServer(JSONObject(), VideoDecoder(emptyMap(), emptySet()) {}, { _, _ -> }, {}, {}, {}, {}, videoPort = ports[0], audioPort = ports[1])
        server.start()
        try {
            connect().use { old ->
                signIn(old)
                connect().use { new ->
                    signIn(new)
                    assertEquals("the old one is closed", -1, old.getInputStream().read())
                }
            }
        } finally {
            server.stop()
        }
    }
}
