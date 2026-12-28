package com.blenderrs.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;

import org.json.JSONArray;

/**
 * Interactive 2D UV Editor canvas displaying live UV islands over a procedural Checker Grid.
 */
public class UvEditorView extends View {
    private final Paint bgPaint = new Paint();
    private final Paint gridA = new Paint();
    private final Paint gridB = new Paint();
    private final Paint borderPaint = new Paint();
    private final Paint triFill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint triStroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private float[] uvTris = new float[0];
    private boolean showChecker = true;

    public UvEditorView(Context context) {
        super(context);
        bgPaint.setColor(0xFF181A1F);
        gridA.setColor(0xFF3A3F4A);
        gridB.setColor(0xFF282C35);
        borderPaint.setColor(0xFFFF8C1A);
        borderPaint.setStyle(Paint.Style.STROKE);
        borderPaint.setStrokeWidth(2.5f);

        triFill.setColor(0x40FF8C1A);
        triFill.setStyle(Paint.Style.FILL);
        triStroke.setColor(0xEEFFD166);
        triStroke.setStyle(Paint.Style.STROKE);
        triStroke.setStrokeWidth(1.6f);
    }

    public void setShowChecker(boolean checker) {
        this.showChecker = checker;
        invalidate();
    }

    public void setUvJson(String raw) {
        try {
            JSONArray arr = new JSONArray(raw);
            float[] out = new float[arr.length()];
            for (int i = 0; i < arr.length(); i++) {
                out[i] = (float) arr.optDouble(i, 0.0);
            }
            uvTris = out;
        } catch (Exception e) {
            uvTris = new float[0];
        }
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        int w = getWidth();
        int h = getHeight();
        if (w <= 0 || h <= 0) return;

        canvas.drawRect(0, 0, w, h, bgPaint);

        if (showChecker) {
            int cells = 8;
            float cw = w / (float) cells;
            float ch = h / (float) cells;
            for (int y = 0; y < cells; y++) {
                for (int x = 0; x < cells; x++) {
                    canvas.drawRect(x * cw, y * ch, (x + 1) * cw, (y + 1) * ch,
                            ((x + y) % 2 == 0) ? gridA : gridB);
                }
            }
        }

        // Draw UV triangles (flipping V so 0 is bottom like Blender)
        float pad = 4f;
        float uw = w - pad * 2f;
        float uh = h - pad * 2f;
        for (int i = 0; i + 5 < uvTris.length; i += 6) {
            float x0 = pad + uvTris[i] * uw;
            float y0 = pad + (1f - uvTris[i + 1]) * uh;
            float x1 = pad + uvTris[i + 2] * uw;
            float y1 = pad + (1f - uvTris[i + 3]) * uh;
            float x2 = pad + uvTris[i + 4] * uw;
            float y2 = pad + (1f - uvTris[i + 5]) * uh;
            android.graphics.Path p = new android.graphics.Path();
            p.moveTo(x0, y0);
            p.lineTo(x1, y1);
            p.lineTo(x2, y2);
            p.close();
            canvas.drawPath(p, triFill);
            canvas.drawPath(p, triStroke);
        }

        canvas.drawRect(1, 1, w - 1, h - 1, borderPaint);
    }
}
