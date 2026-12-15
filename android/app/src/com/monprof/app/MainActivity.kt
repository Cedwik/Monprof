package com.monprof.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import org.json.JSONObject

/**
 * L'interface de MonProf : les pages du site, rangées dans l'appli, affichées sans réseau.
 * Chaque demande de la page passe par [Coeur] (Rust). L'appli n'a aucune permission.
 */
class MainActivity : Activity() {
    private lateinit var web: WebView
    private var pagePrete = false
    private var bilanEnAttente: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Coeur.ouvrir(File(filesDir, "donnees").absolutePath)

        web = WebView(this)
        web.settings.apply {
            javaScriptEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
            setSupportMultipleWindows(false)
            setSupportZoom(false)
            saveFormData = false
        }
        web.webChromeClient = WebChromeClient() // boîtes de confirmation de la page
        web.webViewClient = object : WebViewClient() {
            // La page ne sort jamais de l'appli.
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
                request.url.host != HOTE

            // Seuls les fichiers rangés dans l'appli sont servis ; toute autre adresse reçoit « introuvable ».
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
                val url = request.url
                val nom = (url.path ?: "/").trimStart('/').ifEmpty { "index.html" }
                if (url.scheme != "https" || url.host != HOTE || !NOM_SUR.matches(nom) || nom.startsWith(".")) return introuvable()
                return try {
                    val entetes = mapOf("Content-Security-Policy" to CSP, "X-Content-Type-Options" to "nosniff", "Cache-Control" to "no-store")
                    WebResourceResponse(typeDe(nom), "utf-8", 200, "OK", entetes, assets.open("web/$nom"))
                } catch (e: java.io.IOException) {
                    introuvable()
                }
            }
        }
        web.addJavascriptInterface(Pont(), "MonProfNative")
        setContentView(web)
        web.loadUrl("https://$HOTE/")
        recevoir(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        recevoir(intent)
    }

    @Deprecated("Remplacé par le retour prédictif ; suffisant ici")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else super.onBackPressed()
    }

    @Deprecated("Suffisant sans bibliothèque externe")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == CHOIX_FICHIER && resultCode == RESULT_OK) data?.data?.let { lire(it) }
    }

    /** Un bilan ouvert ou partagé depuis une autre appli (Fichiers, Gmail, Claude…). */
    private fun recevoir(intent: Intent?) {
        when (intent?.action) {
            Intent.ACTION_VIEW -> intent.data?.let { lire(it) }
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                val uri = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
                val texte = intent.getStringExtra(Intent.EXTRA_TEXT)
                if (uri != null) lire(uri) else if (texte != null) montrer(texte)
            }
        }
    }

    /** Lit le fichier choisi (200 Ko au plus). Son contenu est vérifié ensuite par le cœur, rien n'est enregistré ici. */
    private fun lire(uri: Uri) {
        if (uri.scheme != "content") return dire("Ce fichier ne peut pas être ouvert.")
        try {
            val flux = contentResolver.openInputStream(uri) ?: return dire("Fichier illisible.")
            val sortie = ByteArrayOutputStream()
            flux.use {
                val tampon = ByteArray(8192)
                while (true) {
                    val n = it.read(tampon)
                    if (n < 0) break
                    sortie.write(tampon, 0, n)
                    if (sortie.size() > TAILLE_MAX) return dire("Ce fichier est trop gros pour un bilan.")
                }
            }
            montrer(sortie.toString("UTF-8"))
        } catch (e: Exception) {
            dire("Fichier illisible.")
        }
    }

    private fun montrer(texte: String) {
        if (texte.length > TAILLE_MAX) return dire("Ce texte est trop long pour un bilan.")
        if (!pagePrete) {
            bilanEnAttente = texte
            return
        }
        web.evaluateJavascript("window.recevoirBilan(${JSONObject.quote(texte)})", null)
    }

    private fun dire(message: String) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    private fun introuvable() =
        WebResourceResponse("text/plain", "utf-8", 404, "Introuvable", emptyMap(), ByteArrayInputStream(ByteArray(0)))

    private fun typeDe(nom: String) = when (nom.substringAfterLast('.')) {
        "html" -> "text/html"
        "css" -> "text/css"
        "js" -> "text/javascript"
        "png" -> "image/png"
        else -> "application/octet-stream"
    }

    /** Ce que la page peut demander à l'appli. Rien d'autre n'est exposé. */
    inner class Pont {
        @JavascriptInterface
        fun appel(methode: String, url: String, corps: String): String = Coeur.appel(methode, url, corps)

        @JavascriptInterface
        fun info(): String = JSONObject().put("version", BuildInfo.VERSION).put("date", BuildInfo.DATE).toString()

        @JavascriptInterface
        fun choisirFichier() = runOnUiThread {
            val choix = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("application/json", "text/plain", "application/octet-stream"))
            @Suppress("DEPRECATION")
            startActivityForResult(choix, CHOIX_FICHIER)
        }

        @JavascriptInterface
        fun pret() = runOnUiThread {
            pagePrete = true
            bilanEnAttente?.let { montrer(it) }
            bilanEnAttente = null
        }
    }

    companion object {
        /** Adresse interne : elle n'existe pas sur internet, et l'appli n'a pas la permission d'y aller. */
        const val HOTE = "monprof.invalid"
        const val CHOIX_FICHIER = 1
        const val TAILLE_MAX = 200 * 1024
        val NOM_SUR = Regex("[A-Za-z0-9._-]{1,80}")
        const val CSP = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    }
}
