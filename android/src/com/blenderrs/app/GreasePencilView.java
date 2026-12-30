package com.blenderrs.app;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.MotionEvent;
import android.view.View;

import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * v6.9.0: Lightweight Grease Pencil 2D annotation / animation overlay.
 * Supports freehand strokes, multiple frames, onion skinning, undo, clear, and PNG export.
 */
public class GreasePencilView extends View {
    public static class Stroke {
        public final Path path;
        public final int color;
        public final float widthPx;

        public Stroke(Path path, int color, float widthPx) {
            this.path = path;
            this.color = color;
            this.widthPx = widthPx;
        }
    }

    private final Map<Integer, List<Stroke>> frames = new HashMap<>();
    private final Paint drawPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint onionPaint = new Paint(Paint.ANTI_ALIAS_FLAG);

    private int currentFrame = 1;
    private int strokeColor = 0xFFFF9800; // Blender Orange
    private float strokeWidth = 6f;
    private boolean onionSkin = true;
    private boolean drawEnabled = false;
    private Path activePath = null;

    public GreasePencilView(Context context) {
        super(context);
        drawPaint.setStyle(Paint.Style.STROKE);
        drawPaint.setStrokeCap(Paint.Cap.ROUND);
        drawPaint.setStrokeJoin(Paint.Join.ROUND);

        onionPaint.setStyle(Paint.Style.STROKE);
        onionPaint.setStrokeCap(Paint.Cap.ROUND);
        onionPaint.setStrokeJoin(Paint.Join.ROUND);
    }

    public void setDrawEnabled(boolean enabled) {
        this.drawEnabled = enabled;
        setClickable(enabled);
        invalidate();
    }

    public boolean isDrawEnabled() {
        return drawEnabled;
    }

    public void setStrokeColor(int color) {
        this.strokeColor = color;
    }

    public void setStrokeWidthPx(float w) {
        this.strokeWidth = Math.max(2f, Math.min(28f, w));
    }

    public void setOnionSkin(boolean on) {
        this.onionSkin = on;
        invalidate();
    }

    public boolean isOnionSkin() {
        return onionSkin;
    }

    public int getCurrentFrame() {
        return currentFrame;
    }

    public void setCurrentFrame(int frame) {
        this.currentFrame = Math.max(1, frame);
        invalidate();
    }

    public int getFrameStrokeCount(int frame) {
        List<Stroke> list = frames.get(frame);
        return list == null ? 0 : list.size();
    }

    private List<Stroke> getOrCreateFrame(int f) {
        List<Stroke> list = frames.get(f);
        if (list == null) {
            list = new ArrayList<>();
            frames.put(f, list);
        }
        return list;
    }

    public void undoStroke() {
        List<Stroke> list = frames.get(currentFrame);
        if (list != null && !list.isEmpty()) {
            list.remove(list.size() - 1);
            invalidate();
        }
    }

    public void clearCurrentFrame() {
        List<Stroke> list = frames.get(currentFrame);
        if (list != null) {
            list.clear();
            invalidate();
        }
    }

    public byte[] exportFramePng() {
        int w = Math.max(1, getWidth());
        int h = Math.max(1, getHeight());
        Bitmap bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(bmp);
        c.drawColor(Color.TRANSPARENT);
        drawFrameStrokes(c, currentFrame, false);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        bmp.compress(Bitmap.CompressFormat.PNG, 100, out);
        bmp.recycle();
        return out.toByteArray();
    }

    private void drawFrameStrokes(Canvas canvas, int frame, boolean isOnion) {
        List<Stroke> list = frames.get(frame);
        if (list == null) return;
        for (Stroke s : list) {
            if (isOnion) {
                onionPaint.setColor(0x4444AAFF);
                onionPaint.setStrokeWidth(Math.max(2f, s.widthPx * 0.85f));
                canvas.drawPath(s.path, onionPaint);
            } else {
                drawPaint.setColor(s.color);
                drawPaint.setStrokeWidth(s.widthPx);
                canvas.drawPath(s.path, drawPaint);
            }
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        if (onionSkin && currentFrame > 1) {
            drawFrameStrokes(canvas, currentFrame - 1, true);
        }
        drawFrameStrokes(canvas, currentFrame, false);
        if (activePath != null) {
            drawPaint.setColor(strokeColor);
            drawPaint.setStrokeWidth(strokeWidth);
            canvas.drawPath(activePath, drawPaint);
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (!drawEnabled) return false;
        float x = event.getX();
        float y = event.getY();
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                activePath = new Path();
                activePath.moveTo(x, y);
                invalidate();
                return true;
            case MotionEvent.ACTION_MOVE:
                if (activePath != null) {
                    activePath.lineTo(x, y);
                    invalidate();
                }
                return true;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                if (activePath != null) {
                    activePath.lineTo(x, y);
                    getOrCreateFrame(currentFrame).add(new Stroke(activePath, strokeColor, strokeWidth));
                    activePath = null;
                    invalidate();
                }
                return true;
            default:
                return false;
        }
    }
}
