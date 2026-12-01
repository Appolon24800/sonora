package app.sonora.host

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Seals secrets with a key the Android Keystore keeps, so a copy of a sealed file opens nothing.
 * A sealed secret is `iv || ciphertext`.
 */
internal object KeystoreHost {
    private const val STORE = "AndroidKeyStore"
    private const val ALIAS = "app.sonora.secrets"
    private const val TRANSFORM = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12

    /** Seals `plain`. The key is made on first use, which no earlier secret survives. */
    @JvmStatic
    fun seal(plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.doFinal(plain)
        return cipher.iv + sealed
    }

    /** What `seal` sealed under the current key, or `null` for anything else. */
    @JvmStatic
    fun unseal(sealed: ByteArray): ByteArray? {
        if (sealed.size <= IV_BYTES) return null
        val iv = sealed.copyOfRange(0, IV_BYTES)
        return try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
            cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
        } catch (error: Exception) {
            null
        }
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        (store.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val spec = KeyGenParameterSpec.Builder(
            ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE)
        generator.init(spec)
        return generator.generateKey()
    }
}
