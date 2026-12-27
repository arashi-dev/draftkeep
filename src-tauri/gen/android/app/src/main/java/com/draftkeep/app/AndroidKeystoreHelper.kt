package com.draftkeep.app

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import java.io.File
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Hardware-backed Android Keystore wrapper for Draftkeep's 256-bit SQLite3MC master key.
 *
 * The raw DB key is generated in Rust (`getrandom`), encrypted here with a non-exportable
 * AES-256-GCM key in `AndroidKeyStore`, and persisted under `context.noBackupFilesDir`.
 * Never falls back to plaintext storage when Keystore is unavailable or locked.
 */
object AndroidKeystoreHelper {
    private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
    private const val KEY_ALIAS = "draftkeep_master_wrap_key_v1"
    private const val WRAPPED_FILE_NAME = "draftkeep_wrapped_key_v1.bin"
    private const val GCM_IV_LEN = 12
    private const val GCM_TAG_BITS = 128
    private const val CIPHER_TRANSFORMATION = "AES/GCM/NoPadding"

    private fun wrappedFile(context: Context): File =
        File(context.noBackupFilesDir, WRAPPED_FILE_NAME)

    private fun getOrCreateWrappingKey(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        val existing = keyStore.getEntry(KEY_ALIAS, null) as? KeyStore.SecretKeyEntry
        if (existing != null) {
            return existing.secretKey
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                return generateKey(useStrongBox = true)
            } catch (_: StrongBoxUnavailableException) {
                // Fall back to hardware TEE-backed Keystore when StrongBox is unavailable.
            }
        }
        return generateKey(useStrongBox = false)
    }

    private fun generateKey(useStrongBox: Boolean): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val builder = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setRandomizedEncryptionRequired(true)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && useStrongBox) {
            builder.setIsStrongBoxBacked(true)
        }

        generator.init(builder.build())
        return generator.generateKey()
    }

    @Synchronized
    fun getSecret(context: Context): String? {
        val file = wrappedFile(context)
        if (!file.exists()) {
            return null
        }
        val blob = file.readBytes()
        if (blob.size <= GCM_IV_LEN) {
            throw IllegalStateException("Wrapped database key file is corrupted or truncated")
        }
        val iv = blob.copyOfRange(0, GCM_IV_LEN)
        val ciphertext = blob.copyOfRange(GCM_IV_LEN, blob.size)
        val key = getOrCreateWrappingKey()
        val cipher = Cipher.getInstance(CIPHER_TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
        val plaintext = cipher.doFinal(ciphertext)
        return String(plaintext, StandardCharsets.UTF_8)
    }

    @Synchronized
    fun setSecret(context: Context, secret: String) {
        val key = getOrCreateWrappingKey()
        val cipher = Cipher.getInstance(CIPHER_TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val iv = cipher.iv
        require(iv.size == GCM_IV_LEN) { "Unexpected GCM IV length: ${iv.size}" }
        val ciphertext = cipher.doFinal(secret.toByteArray(StandardCharsets.UTF_8))

        val payload = ByteArray(GCM_IV_LEN + ciphertext.size)
        System.arraycopy(iv, 0, payload, 0, GCM_IV_LEN)
        System.arraycopy(ciphertext, 0, payload, GCM_IV_LEN, ciphertext.size)

        val dir = context.noBackupFilesDir
        if (!dir.exists()) {
            dir.mkdirs()
        }
        val target = wrappedFile(context)
        val tmp = File(dir, "$WRAPPED_FILE_NAME.tmp")
        tmp.writeBytes(payload)
        if (!tmp.renameTo(target)) {
            target.writeBytes(payload)
            tmp.delete()
        }
    }
}
