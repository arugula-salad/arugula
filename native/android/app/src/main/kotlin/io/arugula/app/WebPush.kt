// Push's keys and their decrypting (Arugula #1436), as the iPhone's
// Shared/WebPush.swift.
//
// The app subscribes its device at FCM as a browser subscribes at its push
// service: with an ECDH key and a secret of its own (RFC 8291's p256dh and
// auth). Daemons and control encrypt each notification for those keys, and
// control hands FCM only the ciphertext, which the app decrypts here before
// the notification is shown. Plain Java crypto, so the JVM's tests run it.

package io.arugula.app

import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPrivateKeySpec
import java.security.spec.ECPublicKeySpec
import java.security.spec.PKCS8EncodedKeySpec
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import org.json.JSONObject

/** The subscription's keys: [public] is the uncompressed point (65 bytes), [auth] the 16-byte secret. */
class PushKeys(val private: ECPrivateKey, val public: ByteArray, val auth: ByteArray) {
    /** As a subscription carries them: base64url, with no padding. */
    val p256dh get() = base64Url(public)
    val authText get() = base64Url(auth)

    /** As the app keeps them: the private key as PKCS#8. */
    fun json(): String = JSONObject()
        .put("private", base64Url(private.encoded)).put("public", p256dh).put("auth", authText).toString()

    companion object {
        /** New keys, the first time. */
        fun make(): PushKeys {
            val gen = KeyPairGenerator.getInstance("EC")
            gen.initialize(ECGenParameterSpec("secp256r1"))
            val pair = gen.generateKeyPair()
            val auth = ByteArray(16).also { SecureRandom().nextBytes(it) }
            return PushKeys(pair.private as ECPrivateKey, point(pair.public as ECPublicKey), auth)
        }

        fun of(json: String): PushKeys? = runCatching {
            val o = JSONObject(json)
            val private = KeyFactory.getInstance("EC").generatePrivate(PKCS8EncodedKeySpec(fromBase64Url(o.getString("private"))))
            PushKeys(private as ECPrivateKey, fromBase64Url(o.getString("public")), fromBase64Url(o.getString("auth")))
                .takeIf { it.public.size == 65 && it.auth.size == 16 }
        }.getOrNull()

        /** Keys from a private key's raw 32 bytes, as RFC 8291's example gives them. */
        fun raw(private: ByteArray, public: ByteArray, auth: ByteArray) = PushKeys(
            KeyFactory.getInstance("EC").generatePrivate(ECPrivateKeySpec(BigInteger(1, private), WebPush.p256)) as ECPrivateKey,
            public, auth,
        )

        /** A public key as the wire has it: 0x04, then x and y, 32 bytes each. */
        fun point(key: ECPublicKey): ByteArray = byteArrayOf(4) + fixed(key.w.affineX) + fixed(key.w.affineY)

        private fun fixed(n: BigInteger): ByteArray {
            val b = n.toByteArray()
            return when {
                b.size == 32 -> b
                b.size > 32 -> b.copyOfRange(b.size - 32, b.size)
                else -> ByteArray(32 - b.size) + b
            }
        }
    }
}

/** RFC 8291's aes128gcm, the receiving side: one record, as daemons and control send them. */
object WebPush {
    class Failure(s: String) : Exception(s)

    /** P-256's parameters, from a key made for them: Android has no other way to name them that every version takes. */
    val p256: ECParameterSpec by lazy {
        val gen = KeyPairGenerator.getInstance("EC")
        gen.initialize(ECGenParameterSpec("secp256r1"))
        (gen.generateKeyPair().public as ECPublicKey).params
    }

    /** The plaintext of [body] (the RFC 8188 header, then one record), for the subscription whose keys are [keys]. */
    fun decrypt(body: ByteArray, keys: PushKeys): ByteArray {
        if (body.size <= 21) throw Failure("too short")
        val salt = body.copyOfRange(0, 16)
        val rs = (16 until 20).fold(0L) { n, i -> n shl 8 or (body[i].toLong() and 0xff) }
        val idLen = body[20].toInt() and 0xff
        if (body.size < 21 + idLen + 17) throw Failure("too short")
        val asPublic = body.copyOfRange(21, 21 + idLen)
        val sealed = body.copyOfRange(21 + idLen, body.size)
        if (sealed.size > rs) throw Failure("more than one record")
        if (asPublic.size != 65 || asPublic[0] != 4.toByte()) throw Failure("not a P-256 key")

        val sender = KeyFactory.getInstance("EC").generatePublic(
            ECPublicKeySpec(ECPoint(BigInteger(1, asPublic.copyOfRange(1, 33)), BigInteger(1, asPublic.copyOfRange(33, 65))), p256),
        )
        val agree = KeyAgreement.getInstance("ECDH")
        agree.init(keys.private)
        agree.doPhase(sender, true)
        val shared = agree.generateSecret()
        // IKM = HKDF(auth, ECDH, "WebPush: info\0" || ua_public || as_public, 32)
        val ikm = hkdf(keys.auth, shared, "WebPush: info\u0000".toByteArray() + keys.public + asPublic, 32)
        val cek = hkdf(salt, ikm, "Content-Encoding: aes128gcm\u0000".toByteArray(), 16)
        val nonce = hkdf(salt, ikm, "Content-Encoding: nonce\u0000".toByteArray(), 12)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(cek, "AES"), GCMParameterSpec(128, nonce))
        val padded = cipher.doFinal(sealed)
        // The last record ends in 2, then any zeros of padding.
        val end = padded.indexOfLast { it != 0.toByte() }
        if (end < 0 || padded[end] != 2.toByte()) throw Failure("not the last record")
        return padded.copyOfRange(0, end)
    }

    /** HKDF-SHA256 (RFC 5869), for at most one block of output, which is all RFC 8291 asks. */
    private fun hkdf(salt: ByteArray, ikm: ByteArray, info: ByteArray, length: Int): ByteArray {
        val prk = hmac(salt, ikm)
        return hmac(prk, info + byteArrayOf(1)).copyOf(length)
    }

    private fun hmac(key: ByteArray, data: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        return mac.doFinal(data)
    }
}

fun base64Url(b: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(b)

fun fromBase64Url(s: String): ByteArray = Base64.getUrlDecoder().decode(s.trimEnd('='))
