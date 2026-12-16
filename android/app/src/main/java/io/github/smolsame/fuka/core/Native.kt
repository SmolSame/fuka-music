package io.github.smolsame.fuka.core

import android.content.Context

/** The Rust library, which has to know the app's context before its core is made. */
object Native {
    init {
        System.loadLibrary("fuka_mobile")
    }

    @JvmStatic
    external fun attach(context: Context)
}
