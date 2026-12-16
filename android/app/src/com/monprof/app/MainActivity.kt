package com.monprof.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.webkit.JavascriptInterface
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/**
 * L'interface de MonProf : les pages du site, rangées dans l'appli, affichées sans réseau.
 * Chaque demande de la page passe par [Coeur] (Rust).
 * Une seule permission : le micro, pour le mode « Répéter », et seulement pendant qu'on répète.
 * La voix (lecture et reconnaissance) se fait sur le téléphone.
 * Le réseau ne sert qu'à une chose, et seulement si on l'a réglé : la synchronisation avec le site MonProf,
 * faite par le cœur Rust, en HTTPS, vers une adresse Tailscale. La page, elle, ne peut joindre aucune adresse.
 */
class MainActivity : Activity() {
    private lateinit var web: WebView
    private var pagePrete = false
    private var bilanEnAttente: String? = null
    private var voix: TextToSpeech? = null
    private var voixPrete = false
    private var oreille: SpeechRecognizer? = null
    private var retourPhoto: ValueCallback<Array<Uri>>? = null
    private var synchroEnCours = false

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
        web.webChromeClient = object : WebChromeClient() { // boîtes de confirmation de la page, et choix de la photo de profil
            override fun onShowFileChooser(view: WebView, retour: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                retourPhoto?.onReceiveValue(null)
                retourPhoto = retour
                val choix = Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*")
                return try {
                    @Suppress("DEPRECATION")
                    startActivityForResult(choix, CHOIX_PHOTO)
                    true
                } catch (e: Exception) {
                    retourPhoto = null
                    false
                }
            }
        }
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

    override fun onPause() {
        super.onPause()
        voix?.stop()
        oreille?.cancel() // on n'écoute jamais quand l'appli n'est plus à l'écran
    }

    override fun onDestroy() {
        voix?.shutdown()
        oreille?.destroy()
        super.onDestroy()
    }

    // ---------- Site : synchronisation (adresse dans les préférences, code dans le coffre) ----------

    private fun reglagesSite() = getSharedPreferences("site", MODE_PRIVATE)

    private fun synchroniser(manuel: Boolean) {
        if (synchroEnCours) return
        val adresse = reglagesSite().getString("adresse", null)
        val code = Coffre.lire(this)
        if (adresse == null || code == null) {
            if (manuel) finSynchro(JSONObject().put("ok", false).put("message", "Le site n'est pas encore réglé."), true)
            return
        }
        synchroEnCours = true
        Thread {
            val reponse = try {
                JSONObject(Coeur.synchroniser(adresse, code))
            } catch (e: Exception) {
                JSONObject().put("ok", false).put("message", "La synchronisation n'a pas abouti.")
            }
            runOnUiThread {
                synchroEnCours = false
                finSynchro(reponse, manuel)
            }
        }.start()
    }

    private fun finSynchro(reponse: JSONObject, manuel: Boolean) {
        val ok = reponse.optBoolean("ok")
        reglagesSite().edit().putLong("quand", System.currentTimeMillis()).putBoolean("reussie", ok)
            .putString("message", if (ok) "" else reponse.optString("message").take(200)).apply()
        if (pagePrete) web.evaluateJavascript("window.synchroFinie && window.synchroFinie(${reponse.put("manuel", manuel)})", null)
    }

    // ---------- Voix : lire une phrase en anglais (aucune permission) ----------

    private fun parler(texte: String, lent: Boolean) {
        val phrase = texte.take(PHRASE_MAX)
        val v = voix
        if (v == null) {
            // premier usage : la voix du téléphone se prépare, puis lit la phrase
            voix = TextToSpeech(this) { etat ->
                val langue = if (etat == TextToSpeech.SUCCESS) voix?.setLanguage(Locale.US) else null
                voixPrete = langue != null && langue != TextToSpeech.LANG_MISSING_DATA && langue != TextToSpeech.LANG_NOT_SUPPORTED
                if (voixPrete) parler(phrase, lent) else dire("La voix anglaise n'est pas installée sur ce téléphone.")
            }
            return
        }
        if (!voixPrete) return
        v.setSpeechRate(if (lent) 0.6f else 1.0f)
        v.speak(phrase, TextToSpeech.QUEUE_FLUSH, null, "monprof")
    }

    // ---------- Oreille : reconnaître ce qu'on répète, sur le téléphone seulement ----------

    private fun ecouter() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || !SpeechRecognizer.isOnDeviceRecognitionAvailable(this)) {
            return versPage("indisponible", "La reconnaissance vocale sans internet n'existe pas sur ce téléphone.")
        }
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            return requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), DEMANDE_MICRO)
        }
        voix?.stop()
        val o = oreille ?: SpeechRecognizer.createOnDeviceSpeechRecognizer(this).also {
            it.setRecognitionListener(Ecoute())
            oreille = it
        }
        o.cancel()
        o.startListening(demandeEcoute())
    }

    private fun demandeEcoute() = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE, "en-US")
        .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
        .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != DEMANDE_MICRO) return
        if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) ecouter()
        else versPage("refus", "Sans le micro, MonProf ne peut pas vous écouter. Vous pouvez l'autoriser dans les réglages du téléphone.")
    }

    /** Envoie à la page l'état de l'écoute, ou ce qui a été compris. */
    private fun versPage(etat: String, message: String = "", textes: List<String> = emptyList()) {
        if (!pagePrete) return
        val o = JSONObject().put("etat", etat).put("message", message).put("textes", JSONArray(textes.map { it.take(PHRASE_MAX) }.take(5)))
        web.evaluateJavascript("window.voixRecue && window.voixRecue($o)", null)
    }

    private inner class Ecoute : RecognitionListener {
        override fun onReadyForSpeech(params: Bundle?) = versPage("ecoute")
        override fun onResults(results: Bundle?) =
            versPage("resultat", textes = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION).orEmpty())

        override fun onError(error: Int) {
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> versPage("resultat")
                SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE, SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED -> {
                    // l'anglais n'est pas encore téléchargé pour la reconnaissance sans internet : Android propose de le faire
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) oreille?.triggerModelDownload(demandeEcoute())
                    versPage("erreur", "L'anglais n'est pas encore installé pour la reconnaissance sans internet. Acceptez le téléchargement proposé par Android, puis réessayez.")
                }
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> versPage("refus", "Le micro n'est pas autorisé pour MonProf.")
                SpeechRecognizer.ERROR_RECOGNIZER_BUSY -> versPage("erreur", "Le micro est occupé. Réessayez dans un instant.")
                else -> versPage("erreur", "L'écoute n'a pas marché (code $error). Réessayez.")
            }
        }

        override fun onBeginningOfSpeech() {}
        override fun onRmsChanged(rmsdB: Float) {}
        override fun onBufferReceived(buffer: ByteArray?) {}
        override fun onEndOfSpeech() = versPage("analyse")
        override fun onPartialResults(partialResults: Bundle?) {}
        override fun onEvent(eventType: Int, params: Bundle?) {}
    }

    @Deprecated("Remplacé par le retour prédictif ; suffisant ici")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else super.onBackPressed()
    }

    @Deprecated("Suffisant sans bibliothèque externe")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == CHOIX_FICHIER && resultCode == RESULT_OK) data?.data?.let { lire(it) }
        if (requestCode == CHOIX_PHOTO) {
            // la page reçoit l'image choisie (ou rien), la réduit elle-même, puis la confie au cœur qui la vérifie
            val uri = data?.data?.takeIf { resultCode == RESULT_OK && it.scheme == "content" }
            retourPhoto?.onReceiveValue(if (uri != null) arrayOf(uri) else null)
            retourPhoto = null
        }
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

        /** État de la liaison avec le site. Le code n'est jamais rendu à la page : seulement « enregistré ou non ». */
        @JavascriptInterface
        fun siteInfo(): String {
            val r = reglagesSite()
            return JSONObject().put("adresse", r.getString("adresse", "")).put("code", Coffre.present(this@MainActivity))
                .put("quand", r.getLong("quand", 0)).put("reussie", r.getBoolean("reussie", false)).put("message", r.getString("message", "")).toString()
        }

        /** Enregistre l'adresse (vérifiée par le cœur) et, s'il est donné, le code (rangé dans le coffre). */
        @JavascriptInterface
        fun siteRegler(adresse: String, code: String): String {
            val verif = JSONObject(Coeur.verifierAdresse(adresse.take(300)))
            if (!verif.optBoolean("ok")) return verif.toString()
            val c = code.trim()
            if (c.isEmpty() && !Coffre.present(this@MainActivity)) return JSONObject().put("ok", false).put("message", "Entrez le code d'accès du site.").toString()
            if (c.isNotEmpty() && (c.length < 8 || c.length > 200)) return JSONObject().put("ok", false).put("message", "Le code du site fait au moins 8 caractères.").toString()
            return try {
                if (c.isNotEmpty()) Coffre.ranger(this@MainActivity, c)
                reglagesSite().edit().putString("adresse", verif.getString("adresse")).apply()
                verif.toString()
            } catch (e: Exception) {
                JSONObject().put("ok", false).put("message", "Le coffre du téléphone a refusé d'enregistrer le code.").toString()
            }
        }

        @JavascriptInterface
        fun siteOublier() = Coffre.oublier(this@MainActivity)

        @JavascriptInterface
        fun synchroniser(manuel: Boolean) = runOnUiThread { this@MainActivity.synchroniser(manuel) }

        @JavascriptInterface
        fun parler(texte: String, lent: Boolean) = runOnUiThread { this@MainActivity.parler(texte, lent) }

        @JavascriptInterface
        fun ecouter() = runOnUiThread { this@MainActivity.ecouter() }

        @JavascriptInterface
        fun arreterVoix() = runOnUiThread {
            voix?.stop()
            oreille?.cancel()
        }

        @JavascriptInterface
        fun pret() = runOnUiThread {
            pagePrete = true
            bilanEnAttente?.let { montrer(it) }
            bilanEnAttente = null
            this@MainActivity.synchroniser(false) // à l'ouverture, si un site est réglé
        }
    }

    companion object {
        /** Adresse interne : elle n'existe pas sur internet, et l'appli n'a pas la permission d'y aller. */
        const val HOTE = "monprof.invalid"
        const val CHOIX_FICHIER = 1
        const val DEMANDE_MICRO = 2
        const val CHOIX_PHOTO = 3
        const val PHRASE_MAX = 300
        const val TAILLE_MAX = 200 * 1024
        val NOM_SUR = Regex("[A-Za-z0-9._-]{1,80}")
        const val CSP = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    }
}
