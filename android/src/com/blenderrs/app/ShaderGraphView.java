package com.blenderrs.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Lightweight 2D touch-friendly Shader Node Graph canvas displaying
 * active PBR nodes and Bezier links from Rust's ShaderGraph JSON.
 */
public class ShaderGraphView extends View {
    private final Paint bgPaint = new Paint();
    private final Paint gridPaint = new Paint();
    private final Paint nodePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint headerPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint linkPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint pinPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path linkPath = new Path();
    private final RectF rect = new RectF();

    private JSONArray nodes = new JSONArray();
    private JSONArray links = new JSONArray();

    public ShaderGraphView(Context ctx) {
        super(ctx);
        bgPaint.setColor(0xFF161920);
        gridPaint.setColor(0xFF232833);
        gridPaint.setStrokeWidth(1.2f);
        nodePaint.setColor(0xEE262C36);
        headerPaint.setColor(0xFFE07A1F);
        borderPaint.setColor(0xFF556070);
        borderPaint.setStyle(Paint.Style.STROKE);
        borderPaint.setStrokeWidth(2.0f);
        linkPaint.setColor(0xFFF5A623);
        linkPaint.setStyle(Paint.Style.STROKE);
        linkPaint.setStrokeWidth(3.2f);
        textPaint.setColor(Color.WHITE);
        textPaint.setTextSize(22f);
        pinPaint.setColor(0xFF50E3C2);
    }

    public void setGraphJson(String raw) {
        try {
            JSONObject obj = new JSONObject(raw);
            nodes = obj.optJSONArray("nodes");
            links = obj.optJSONArray("links");
            if (nodes == null) nodes = new JSONArray();
            if (links == null) links = new JSONArray();
        } catch (Exception ignored) {
            nodes = new JSONArray();
            links = new JSONArray();
        }
        invalidate();
    }

    private float[] findNodeCenter(int id, float w, float h, boolean outPin) {
        for (int i = 0; i < nodes.length(); i++) {
            JSONObject n = nodes.optJSONObject(i);
            if (n != null && n.optInt("id", -1) == id) {
                float nw = w * 0.21f;
                float cx = (float) n.optDouble("x", 0.5) * w;
                float cy = (float) n.optDouble("y", 0.5) * h;
                return new float[]{outPin ? cx + nw * 0.5f : cx - nw * 0.5f, cy};
            }
        }
        return null;
    }

    @Override
    protected void onDraw(Canvas c) {
        float w = getWidth();
        float h = getHeight();
        c.drawRect(0, 0, w, h, bgPaint);

        // Subtle node editor grid
        float step = 36f;
        for (float x = 0; x < w; x += step) c.drawLine(x, 0, x, h, gridPaint);
        for (float y = 0; y < h; y += step) c.drawLine(0, y, w, y, gridPaint);

        // Links (cubic bezier)
        for (int i = 0; i < links.length(); i++) {
            JSONObject l = links.optJSONObject(i);
            if (l == null) continue;
            float[] a = findNodeCenter(l.optInt("from", -1), w, h, true);
            float[] b = findNodeCenter(l.optInt("to", -1), w, h, false);
            if (a == null || b == null) continue;
            float dx = Math.max(40f, Math.abs(b[0] - a[0]) * 0.5f);
            linkPath.reset();
            linkPath.moveTo(a[0], a[1]);
            linkPath.cubicTo(a[0] + dx, a[1], b[0] - dx, b[1], b[0], b[1]);
            c.drawPath(linkPath, linkPaint);
        }

        // Nodes
        float nw = Math.max(96f, w * 0.21f);
        float nh = 68f;
        for (int i = 0; i < nodes.length(); i++) {
            JSONObject n = nodes.optJSONObject(i);
            if (n == null) continue;
            float cx = (float) n.optDouble("x", 0.5) * w;
            float cy = (float) n.optDouble("y", 0.5) * h;
            int kind = n.optInt("kind", 0);
            int hdrCol = 0xFF3E6BA8;
            if (kind == 1) hdrCol = 0xFF9C5BD4;
            else if (kind == 2) hdrCol = 0xFF2FA89B;
            else if (kind == 3 || kind == 4) hdrCol = 0xFFCF8A2A;
            else if (kind == 5) hdrCol = 0xFFD94A38;
            else if (kind == 6) hdrCol = 0xFF389C56;

            rect.set(cx - nw * 0.5f, cy - nh * 0.5f, cx + nw * 0.5f, cy + nh * 0.5f);
            c.drawRoundRect(rect, 10f, 10f, nodePaint);
            c.drawRoundRect(rect, 10f, 10f, borderPaint);

            headerPaint.setColor(hdrCol);
            rect.set(cx - nw * 0.5f, cy - nh * 0.5f, cx + nw * 0.5f, cy - nh * 0.5f + 26f);
            c.drawRoundRect(rect, 8f, 8f, headerPaint);

            String title = n.optString("title", "Node");
            textPaint.setTextSize(18f);
            c.drawText(title, cx - nw * 0.44f, cy - nh * 0.5f + 19f, textPaint);

            textPaint.setTextSize(16f);
            String pv = String.format("p: %.1f", n.optDouble("p", 0.0));
            c.drawText(pv, cx - nw * 0.44f, cy + 16f, textPaint);

            c.drawCircle(cx - nw * 0.5f, cy, 5.5f, pinPaint);
            c.drawCircle(cx + nw * 0.5f, cy, 5.5f, pinPaint);
        }
    }
}
