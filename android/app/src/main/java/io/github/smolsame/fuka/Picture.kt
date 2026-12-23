package io.github.smolsame.fuka

import coil3.intercept.Interceptor
import coil3.network.HttpException
import coil3.request.ErrorResult
import coil3.request.ImageResult

/** The cover listed at [url], to be drawn [edge] pixels wide. */
data class Picture(val url: String, val edge: Int)

/** Asks for a [Picture] at the size that suits it, and for the listed one when the server has no such size. */
object PictureSizes : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val picture = chain.request.data as? Picture ?: return chain.proceed()
        val urls = Fuka.core.coversAt(picture.url, picture.edge.toUInt())
        var result = chain.ask(urls.first())
        for (url in urls.drop(1)) {
            if ((result as? ErrorResult)?.throwable !is HttpException) break
            result = chain.ask(url)
        }
        return result
    }

    private suspend fun Interceptor.Chain.ask(url: String) =
        withRequest(request.newBuilder().data(url).build()).proceed()
}
