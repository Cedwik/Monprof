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
}
