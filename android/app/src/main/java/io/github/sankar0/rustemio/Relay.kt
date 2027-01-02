package io.github.sankar0.rustemio

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.io.DataInputStream
import java.io.IOException
import java.net.InetSocketAddress
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import kotlin.concurrent.thread
import kotlin.experimental.xor

/** The same road as in src/relay.rs: two public relays (MQTT) at once, and everything sealed with a key made from the
 * room's code, which the relays never see. Slow to make on purpose: see the Windows side. */
class Seal(code: String) {
    private val key: SecretKeySpec
    val topic: String
    init {
        val k = stretch(code)
        key = SecretKeySpec(hash(k + "key".toByteArray()), "AES")
        topic = "rustemio/party/" + hash(k + "topic".toByteArray()).take(16).joinToString("") { "%02x".format(Locale.ROOT, it) }
    }
    fun close(d: ByteArray): ByteArray {
        val n = ByteArray(12).also { random.nextBytes(it) }
        val c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(128, n))
        // Here the tag comes last; on the way it stands before the words.
        val o = c.doFinal(d); val at = o.size - 16
        return n + o.copyOfRange(at, o.size) + o.copyOfRange(0, at)
    }
    fun open(d: ByteArray): ByteArray? = if (d.size < 29) null else try {
        val c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, d, 0, 12))
        c.doFinal(d.copyOfRange(28, d.size) + d.copyOfRange(12, 28))
    } catch (_: Exception) { null }
    companion object {
        private const val LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ23456789"
        private val random = SecureRandom()
        private fun hash(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b)
        private fun stretch(code: String): ByteArray {
            val salt = "rustemio party 1".toByteArray()
            try { return SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(PBEKeySpec(code.toCharArray(), salt, 300_000, 256)).encoded } catch (_: Exception) { }
            // Android 7 has no such factory.
            val m = Mac.getInstance("HmacSHA256"); m.init(SecretKeySpec(code.toByteArray(), "HmacSHA256"))
            var u = m.doFinal(salt + byteArrayOf(0, 0, 0, 1)); val out = u.copyOf()
            repeat(299_999) { u = m.doFinal(u); for (i in out.indices) out[i] = out[i] xor u[i] }
            return out
        }
        fun newCode() = String(CharArray(10) { LETTERS[random.nextInt(LETTERS.length)] })
        fun show(c: String) = if (c.length == 10) "${c.take(5)}-${c.drop(5)}" else c
        /** The code in what was typed, or in a whole invitation. */
        fun find(s: String): String? {
            fun tidy(w: String) = w.filter { it != '-' }.uppercase(Locale.ROOT).takeIf { c -> c.length == 10 && c.all { it in LETTERS } }
            return s.split(Regex("[^A-Za-z0-9-]+")).filter { '-' in it }.firstNotNullOfOrNull { tidy(it) } ?: tidy(s.filter { !it.isWhitespace() })
        }
    }
}

/** [got] is called on the main thread with every message that opens, and with nothing when a relay has been reached. */
class Line(seal: Seal, got: (ByteArray?) -> Unit) {
    private val relays = listOf("broker.emqx.io", "broker.hivemq.com").map { Relay(it, seal, got) }
    fun send(d: ByteArray) = relays.forEach { it.send(d) }
    fun stop() = relays.forEach { it.stop() }
    fun wake() = relays.forEach { it.wake() }
}
private class Relay(private val host: String, private val seal: Seal, private val got: (ByteArray?) -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val writer = Executors.newSingleThreadScheduledExecutor()
    @Volatile private var sock: SSLSocket? = null
    @Volatile private var up = false
    @Volatile private var over = false
    @Volatile private var heard = 0L
    @Volatile private var rest = 1000L
    private val lock = Object()
    init {
        writer.scheduleWithFixedDelay({ if (up) { if (SystemClock.elapsedRealtime() - heard > 50_000) drop() else write(packet(0xc0, ByteArray(0))) } }, 15, 15, TimeUnit.SECONDS)
        thread(name = "relay", isDaemon = true) { while (!over) { try { run() } catch (_: Exception) { }; up = false; drop(); if (!over) synchronized(lock) { lock.wait(rest) }; rest = minOf(rest * 2, 20_000) } }
    }
    private fun drop() { try { sock?.close() } catch (_: IOException) { } }
    private fun packet(kind: Int, body: ByteArray): ByteArray {
        val h = ArrayList<Byte>(); h.add(kind.toByte()); var n = body.size
        do { val b = n % 128; n /= 128; h.add((if (n > 0) b or 128 else b).toByte()) } while (n > 0)
        return h.toByteArray() + body
    }
    private fun text(s: String): ByteArray { val b = s.toByteArray(); return byteArrayOf((b.size shr 8).toByte(), b.size.toByte()) + b }
    private fun write(b: ByteArray) { try { sock?.outputStream?.apply { write(b); flush() } } catch (_: Exception) { drop() } }
    private fun run() {
        val s = SSLSocketFactory.getDefault().createSocket() as SSLSocket; sock = s
        s.sslParameters = s.sslParameters.apply { endpointIdentificationAlgorithm = "HTTPS" }
        s.soTimeout = 15_000; s.connect(InetSocketAddress(host, 8883), 12_000); s.startHandshake()
        s.outputStream.write(packet(0x10, text("MQTT") + byteArrayOf(4, 2, 0, 40) + text("r" + java.lang.Long.toHexString(SecureRandom().nextLong()))) + packet(0x82, byteArrayOf(0, 1) + text(seal.topic) + byteArrayOf(0)))
        s.outputStream.flush()
        val i = DataInputStream(s.inputStream.buffered())
        while (!over) {
            val kind = i.readUnsignedByte(); var n = 0; var at = 0
            while (true) { val b = i.readUnsignedByte(); n = n or ((b and 127) shl (7 * at)); if (b < 128) break; if (++at > 3) return }
            if (n > 65536) return
            val body = ByteArray(n).also { i.readFully(it) }; heard = SystemClock.elapsedRealtime()
            when (kind shr 4) {
                2 -> if (n < 2 || body[1].toInt() != 0) return
                9 -> { if (n < 3 || body[2] < 0) return; s.soTimeout = 60_000; up = true; rest = 1000; main.post { if (!over) got(null) } }
                3 -> if (n > 2) { val skip = 2 + ((body[0].toInt() and 255) shl 8 or (body[1].toInt() and 255)); if (n > skip) seal.open(body.copyOfRange(skip, n))?.let { m -> main.post { if (!over) got(m) } } }
            }
        }
    }
    fun send(d: ByteArray) { if (!over) writer.execute { if (up) write(packet(0x30, text(seal.topic) + d)) } }
    /** After the device was asleep the connection may be dead without having said so. */
    fun wake() { if (SystemClock.elapsedRealtime() - heard > 15_000) { rest = 1000; thread { drop() }; synchronized(lock) { lock.notifyAll() } } }
    /** The goodbye goes out first. */
    fun stop() { over = true; writer.execute { write(packet(0xe0, ByteArray(0))); drop() }; writer.shutdown(); synchronized(lock) { lock.notifyAll() } }
}
