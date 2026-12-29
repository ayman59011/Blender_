package com.blenderrs.app;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.MediaMuxer;

import java.io.File;
import java.nio.ByteBuffer;

/**
 * Pure Android-SDK MP4 video exporter using built-in MediaCodec (H.264/AVC) + MediaMuxer.
 * Zero FFmpeg or third-party dependencies.
 */
public final class Mp4Exporter {
    private Mp4Exporter() {}

    public static void encodeAnimationToMp4(
            File outFile,
            int width,
            int height,
            int fps,
            int frameCount,
            int samples
    ) throws Exception {
        // Align dimensions to even integers for H.264 compatibility
        int w = (Math.max(128, width) / 2) * 2;
        int h = (Math.max(128, height) / 2) * 2;
        int bitrate = Math.max(800_000, w * h * 6);

        MediaFormat format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, w, h);
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        format.setInteger(MediaFormat.KEY_BIT_RATE, bitrate);
        format.setInteger(MediaFormat.KEY_FRAME_RATE, Math.max(1, fps));
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);

        MediaCodec codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
        codec.start();

        MediaMuxer muxer = new MediaMuxer(outFile.getAbsolutePath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        int trackIndex = -1;
        boolean muxerStarted = false;
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        long frameDurationUs = 1_000_000L / Math.max(1, fps);

        try {
            int[] pixels = new int[w * h];
            byte[] yuv = new byte[w * h * 3 / 2];

            for (int f = 0; f < frameCount; f++) {
                NativeBridge.animSetFrame(1f + f);
                byte[] png = NativeBridge.renderPathTracePng(w, h, samples, false);
                if (png != null && png.length > 16) {
                    Bitmap bmp = BitmapFactory.decodeByteArray(png, 0, png.length);
                    if (bmp != null) {
                        Bitmap scaled = (bmp.getWidth() == w && bmp.getHeight() == h)
                                ? bmp
                                : Bitmap.createScaledBitmap(bmp, w, h, true);
                        scaled.getPixels(pixels, 0, w, 0, 0, w, h);
                        if (scaled != bmp) scaled.recycle();
                        bmp.recycle();
                    }
                }
                argbToNv12(pixels, yuv, w, h);

                int inIdx = codec.dequeueInputBuffer(10_000);
                if (inIdx >= 0) {
                    ByteBuffer inBuf = codec.getInputBuffer(inIdx);
                    if (inBuf != null) {
                        inBuf.clear();
                        int len = Math.min(inBuf.capacity(), yuv.length);
                        inBuf.put(yuv, 0, len);
                        codec.queueInputBuffer(inIdx, 0, len, f * frameDurationUs, 0);
                    }
                }
                int[] state = drain(codec, muxer, info, trackIndex, muxerStarted);
                trackIndex = state[0];
                muxerStarted = state[1] != 0;
            }

            // Signal EOS
            int inIdx = codec.dequeueInputBuffer(10_000);
            if (inIdx >= 0) {
                codec.queueInputBuffer(inIdx, 0, 0, frameCount * frameDurationUs, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
            }
            for (int i = 0; i < 40; i++) {
                int[] state = drain(codec, muxer, info, trackIndex, muxerStarted);
                trackIndex = state[0];
                muxerStarted = state[1] != 0;
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
            }
        } finally {
            try { codec.stop(); } catch (Exception ignored) {}
            try { codec.release(); } catch (Exception ignored) {}
            try { if (muxerStarted) muxer.stop(); } catch (Exception ignored) {}
            try { muxer.release(); } catch (Exception ignored) {}
        }
    }

    private static int[] drain(
            MediaCodec codec, MediaMuxer muxer, MediaCodec.BufferInfo info, int trackIndex, boolean started
    ) {
        while (true) {
            int outIdx = codec.dequeueOutputBuffer(info, 5_000);
            if (outIdx == MediaCodec.INFO_TRY_AGAIN_LATER) break;
            if (outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                if (!started) {
                    trackIndex = muxer.addTrack(codec.getOutputFormat());
                    muxer.start();
                    started = true;
                }
            } else if (outIdx >= 0) {
                ByteBuffer outBuf = codec.getOutputBuffer(outIdx);
                if (outBuf != null && (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0 && info.size > 0 && started) {
                    outBuf.position(info.offset);
                    outBuf.limit(info.offset + info.size);
                    muxer.writeSampleData(trackIndex, outBuf, info);
                }
                codec.releaseOutputBuffer(outIdx, false);
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
            }
        }
        return new int[]{trackIndex, started ? 1 : 0};
    }

    private static void argbToNv12(int[] argb, byte[] yuv, int width, int height) {
        int yIndex = 0;
        int uvIndex = width * height;
        int idx = 0;
        for (int j = 0; j < height; j++) {
            for (int i = 0; i < width; i++) {
                int c = argb[idx++];
                int r = (c >> 16) & 0xFF;
                int g = (c >> 8) & 0xFF;
                int b = c & 0xFF;
                int y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
                yuv[yIndex++] = (byte) Math.max(0, Math.min(255, y));
                if ((j & 1) == 0 && (i & 1) == 0 && uvIndex + 1 < yuv.length) {
                    int u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                    int v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                    yuv[uvIndex++] = (byte) Math.max(0, Math.min(255, u));
                    yuv[uvIndex++] = (byte) Math.max(0, Math.min(255, v));
                }
            }
        }
    }
}
