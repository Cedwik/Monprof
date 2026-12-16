package com.monprof.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Le code d'accès du site, gardé chiffré : la clé de chiffrement reste dans le coffre du téléphone
 * (Android Keystore) et n'en sort jamais. La page de l'appli ne peut pas relire le code.
 */
object Coffre {
    private const val ALIAS = "monprof-site"
    private const val PREFS = "site"

    private fun cle(): SecretKey {
        val coffre = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (coffre.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val fabrique = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        fabrique.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return fabrique.generateKey()
    }

    fun ranger(ctx: Context, code: String) {
        val chiffre = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, cle()) }
        val texte = chiffre.doFinal(code.toByteArray(Charsets.UTF_8))
        val valeur = Base64.encodeToString(chiffre.iv, Base64.NO_WRAP) + ":" + Base64.encodeToString(texte, Base64.NO_WRAP)
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("code", valeur).apply()
    }

    fun lire(ctx: Context): String? = try {
        val valeur = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("code", null)
        val (iv, texte) = valeur!!.split(":").map { Base64.decode(it, Base64.NO_WRAP) }
        val chiffre = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, cle(), GCMParameterSpec(128, iv)) }
        String(chiffre.doFinal(texte), Charsets.UTF_8)
    } catch (e: Exception) {
        null
    }

    fun present(ctx: Context): Boolean = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).contains("code")

    fun oublier(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().clear().apply()
        try {
            KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(ALIAS)
        } catch (e: Exception) {
            // la clé n'existait pas
        }
    }
}
