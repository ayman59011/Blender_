package com.blenderrs.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Lightweight 2D Animation Curve (Graph Editor) view backed by NativeBridge.getGraphJson().
 */
public class GraphEditorView extends View {
    private static final int[] TRACK_COLORS = {
            0xFFFF5F5F, 0xFF62D862, 0xFF5FA2FF,
            0xFFFFB84D, 0xFFC57BFF, 0xFF4CE5EA
    };

    private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint gridPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint linePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint keyPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint headPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();

    private JSONObject data = null;

    public GraphEditorView(Context ctx) {
        super(ctx);
        bgPaint.setColor(0xFF12141A);
        gridPaint.setColor(0xFF282C36);
        gridPaint.setStrokeWidth(1.5f);
        linePaint.setStyle(Paint.Style.STROKE);
        linePaint.setStrokeWidth(3.0f);
        keyPaint.setStyle(Paint.Style.FILL);
        headPaint.setColor(0xFFFF8C1A);
        headPaint.setStrokeWidth(3.0f);
        textPaint.setColor(0xFF9EA5B1);
        textPaint.setTextSize(22f);
    }

    public void setGraphJson(String json) {
        try {
            this.data = new JSONObject(json);
        } catch (Exception e) {
            this.data = null;
        }
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float w = getWidth();
        float h = getHeight();
        canvas.drawRect(0, 0, w, h, bgPaint);

        float pad = 18f;
        float gw = Math.max(1f, w - pad * 2f);
        float gh = Math.max(1f, h - pad * 2f);

        for (int i = 0; i <= 4; i++) {
            float y = pad + gh * i / 4f;
            canvas.drawLine(pad, y, pad + gw, y, gridPaint);
            float x = pad + gw * i / 4f;
            canvas.drawLine(x, pad, x, pad + gh, gridPaint);
        }

        if (data == null) {
            canvas.drawText("No keyframes", pad + 8f, h * 0.5f, textPaint);
            return;
        }

        JSONArray tracks = data.optJSONArray("tracks");
        float start = (float) data.optDouble("start", 1);
        float end = (float) data.optDouble("end", 120);
        float cur = (float) data.optDouble("frame", start);
        float span = Math.max(1f, end - start);

        if (tracks == null || tracks.length() == 0) {
            canvas.drawText("No keyframes on selection", pad + 8f, h * 0.5f, textPaint);
        } else {
            float minV = Float.MAX_VALUE;
            float maxV = -Float.MAX_VALUE;
            for (int ti = 0; ti < tracks.length(); ti++) {
                JSONObject tr = tracks.optJSONObject(ti);
                if (tr == null) continue;
                JSONArray curve = tr.optJSONArray("curve");
                if (curve == null) continue;
                for (int i = 0; i < curve.length(); i++) {
                    float v = (float) curve.optDouble(i, 0);
                    if (v < minV) minV = v;
                    if (v > maxV) maxV = v;
                }
            }
            if (minV == Float.MAX_VALUE) { minV = -1f; maxV = 1f; }
            if (Math.abs(maxV - minV) < 0.05f) { minV -= 0.5f; maxV += 0.5f; }
            float vSpan = maxV - minV;

            for (int ti = 0; ti < tracks.length(); ti++) {
                JSONObject tr = tracks.optJSONObject(ti);
                if (tr == null) continue;
                int col = TRACK_COLORS[ti % TRACK_COLORS.length];
                linePaint.setColor(col);
                keyPaint.setColor(col);
                JSONArray curve = tr.optJSONArray("curve");
                if (curve != null && curve.length() > 1) {
                    path.reset();
                    for (int i = 0; i < curve.length(); i++) {
                        float x = pad + gw * i / (curve.length() - 1f);
                        float v = (float) curve.optDouble(i, 0);
                        float y = pad + gh * (1f - (v - minV) / vSpan);
                        if (i == 0) path.moveTo(x, y);
                        else path.lineTo(x, y);
                    }
                    canvas.drawPath(path, linePaint);
                }
                JSONArray keys = tr.optJSONArray("keys");
                if (keys != null) {
                    for (int ki = 0; ki < keys.length(); ki++) {
                        JSONArray k = keys.optJSONArray(ki);
                        if (k == null || k.length() < 2) continue;
                        float fr = (float) k.optDouble(0, start);
                        float v = (float) k.optDouble(1, 0);
                        float x = pad + gw * ((fr - start) / span);
                        float y = pad + gh * (1f - (v - minV) / vSpan);
                        canvas.drawCircle(x, y, 5.5f, keyPaint);
                        canvas.drawCircle(x, y, 2.2f, bgPaint);
                    }
                }
            }
        }

        float hx = pad + gw * Math.max(0f, Math.min(1f, (cur - start) / span));
        canvas.drawLine(hx, 0, hx, h, headPaint);
        canvas.drawText(String.format("F %.0f", cur), Math.min(w - 75f, hx + 6f), 22f, textPaint);
    }
}
