package io.github.smolsame.fuka.play

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.util.UnstableApi
import coil3.SingletonImageLoader
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import io.github.smolsame.fuka.Picture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** Reads the cover of the notification the way the pages do, out of the same cache. */
@OptIn(UnstableApi::class)
class CoverLoader(private val context: Context, private val scope: CoroutineScope) : BitmapLoader {
    override fun supportsMimeType(mimeType: String) = mimeType.startsWith("image/")

    override fun decodeBitmap(data: ByteArray): ListenableFuture<Bitmap> =
        when (val bitmap = BitmapFactory.decodeByteArray(data, 0, data.size)) {
            null -> Futures.immediateFailedFuture(IllegalArgumentException("not a picture"))
            else -> Futures.immediateFuture(bitmap)
        }

    override fun loadBitmap(uri: Uri): ListenableFuture<Bitmap> {
        val answer = SettableFuture.create<Bitmap>()
        val request = ImageRequest.Builder(context)
            .data(Picture(uri.toString(), CorePlayer.ARTWORK))
            .size(CorePlayer.ARTWORK)
            // the system draws it in its own process, which a hardware bitmap does not reach
            .allowHardware(false)
            .build()
        scope.launch {
            when (val result = SingletonImageLoader.get(context).execute(request)) {
                is SuccessResult -> answer.set(result.image.toBitmap())
                is ErrorResult -> answer.setException(result.throwable)
            }
        }.invokeOnCompletion { answer.cancel(false) }
        return answer
    }
}
