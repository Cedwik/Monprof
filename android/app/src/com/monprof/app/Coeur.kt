package com.monprof.app

/** Le cœur de l'appli, écrit en Rust (android/rust, qui appelle coeur/). */
object Coeur {
    init {
        System.loadLibrary("monprof")
    }

    @JvmStatic
    external fun ouvrir(dossier: String)

    @JvmStatic
    external fun appel(methode: String, url: String, corps: String): String

    /** Vérifie l'adresse du site (https et nom Tailscale seulement). Renvoie du JSON. */
    @JvmStatic
    external fun verifierAdresse(adresse: String): String

    /** Échange avec le site, en HTTPS. Bloquant : à appeler hors du fil de l'écran. Renvoie du JSON. */
    @JvmStatic
    external fun synchroniser(adresse: String, code: String): String
}
