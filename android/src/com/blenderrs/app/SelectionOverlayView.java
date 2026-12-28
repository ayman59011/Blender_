package com.blenderrs.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;

import java.util.ArrayList;
import java.util.List;

/**
 * Transparent screen-space overlay rendering live Box Select rectangle,
 * Lasso polyline/polygon, and Knife cut line over the GL viewport.
 */
public class SelectionOverlayView extends View {
    public static final int TOOL_BOX = 6;
    public static final int TOOL_LASSO = 7;
    public static final int TOOL_KNIFE = 8;

    private final Paint strokePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final List<float[]> points = new ArrayList<>();
    private int activeTool = -1;

    public SelectionOverlayView(Context context) {
        super(context);
        setClickable(false);
        setFocusable(false);

        strokePaint.setStyle(Paint.Style.STROKE);
        strokePaint.setStrokeWidth(4.5f);
        strokePaint.setPathEffect(new DashPathEffect(new float[]{14f, 10f}, 0f));

        fillPaint.setStyle(Paint.Style.FILL);
    }

    public void begin(int tool, float x, float y) {
        this.activeTool = tool;
        points.clear();
        points.add(new float[]{x, y});
        invalidate();
    }

    public void update(float x, float y) {
        if (activeTool < TOOL_BOX || points.isEmpty()) return;
        if (activeTool == TOOL_LASSO) {
            float[] last = points.get(points.size() - 1);
            if (Math.hypot(x - last[0], y - last[1]) > 8.0 && points.size() < 256) {
                points.add(new float[]{x, y});
            }
        } else {
            if (points.size() == 1) {
                points.add(new float[]{x, y});
            } else {
                float[] last = points.get(points.size() - 1);
                last[0] = x;
                last[1] = y;
            }
        }
        invalidate();
    }

    public void clear() {
        activeTool = -1;
        points.clear();
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        if (points.size() < 2) return;

        if (activeTool == TOOL_BOX) {
            float[] a = points.get(0);
            float[] b = points.get(points.size() - 1);
            float l = Math.min(a[0], b[0]);
            float r = Math.max(a[0], b[0]);
            float t = Math.min(a[1], b[1]);
            float bt = Math.max(a[1], b[1]);
            fillPaint.setColor(0x282CE3F5);
            strokePaint.setColor(0xE62CE3F5);
            canvas.drawRect(l, t, r, bt, fillPaint);
            canvas.drawRect(l, t, r, bt, strokePaint);
        } else if (activeTool == TOOL_LASSO) {
            path.reset();
            path.moveTo(points.get(0)[0], points.get(0)[1]);
            for (int i = 1; i < points.size(); i++) {
                path.lineTo(points.get(i)[0], points.get(i)[1]);
            }
            path.close();
            fillPaint.setColor(0x282CE3F5);
            strokePaint.setColor(0xE62CE3F5);
            canvas.drawPath(path, fillPaint);
            canvas.drawPath(path, strokePaint);
        } else if (activeTool == TOOL_KNIFE) {
            float[] a = points.get(0);
            float[] b = points.get(points.size() - 1);
            strokePaint.setColor(0xFFFF8C1A);
            canvas.drawLine(a[0], a[1], b[0], b[1], strokePaint);
            fillPaint.setColor(0xFFFFD166);
            canvas.drawCircle(a[0], a[1], 9f, fillPaint);
            canvas.drawCircle(b[0], b[1], 9f, fillPaint);
        }
    }
}
