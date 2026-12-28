package com.blenderrs.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.util.TypedValue;
import android.view.MotionEvent;
import android.view.View;

public class PieMenuView extends View {
    public interface Listener {
        void onItemSelected(int index, float triggerX, float triggerY);
        void onDismissed();
    }

    private final Paint bgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint wedgePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint wedgeHoverPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint strokePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint centerPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint textPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint subTextPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF outerRect = new RectF();

    private float cx = 0f;
    private float cy = 0f;
    private float triggerX = 0f;
    private float triggerY = 0f;
    private float innerR;
    private float outerR;
    private int hovered = -1;
    private String[] labels = Strings.pieLabels();
    private Listener listener;

    public PieMenuView(Context context) {
        super(context);
        innerR = dp(36);
        outerR = dp(126);

        bgPaint.setColor(0x660E1014);
        wedgePaint.setColor(0xEE262930);
        wedgeHoverPaint.setColor(0xF5FF8C1A);

        strokePaint.setColor(0xFF4B505A);
        strokePaint.setStyle(Paint.Style.STROKE);
        strokePaint.setStrokeWidth(dp(1.2f));

        centerPaint.setColor(0xEE1B1D22);

        textPaint.setColor(0xFFECEEF2);
        textPaint.setTextSize(sp(11.5f));
        textPaint.setTextAlign(Paint.Align.CENTER);
        textPaint.setFakeBoldText(true);

        subTextPaint.setColor(0xFF9EA5B1);
        subTextPaint.setTextSize(sp(10f));
        subTextPaint.setTextAlign(Paint.Align.CENTER);

        setVisibility(View.GONE);
    }

    public void setListener(Listener listener) {
        this.listener = listener;
    }

    public void showAt(float rawX, float rawY) {
        this.labels = Strings.pieLabels();
        this.triggerX = rawX;
        this.triggerY = rawY;
        float margin = outerR + dp(18);
        float w = Math.max(getWidth(), margin * 2f);
        float h = Math.max(getHeight(), margin * 2f);
        this.cx = Math.max(margin, Math.min(w - margin, rawX));
        this.cy = Math.max(margin, Math.min(h - margin, rawY));
        this.hovered = -1;
        setVisibility(View.VISIBLE);
        bringToFront();
        invalidate();
    }

    public void dismiss() {
        setVisibility(View.GONE);
        hovered = -1;
        if (listener != null) {
            listener.onDismissed();
        }
    }

    private int hitWedge(float x, float y) {
        float dx = x - cx;
        float dy = y - cy;
        float dist = (float) Math.hypot(dx, dy);
        if (dist < innerR || dist > outerR + dp(34)) {
            return -1;
        }
        double deg = Math.toDegrees(Math.atan2(dy, dx));
        // Wedge 0 centered at -90 deg (top)
        double shifted = (deg + 90.0 + 22.5 + 360.0) % 360.0;
        return (int) (shifted / 45.0) % 8;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        canvas.drawRect(0, 0, getWidth(), getHeight(), bgPaint);

        outerRect.set(cx - outerR, cy - outerR, cx + outerR, cy + outerR);

        for (int i = 0; i < 8; i++) {
            float startDeg = -90f - 22.5f + i * 45f;
            boolean active = (i == hovered);
            canvas.drawArc(outerRect, startDeg, 45f, true, active ? wedgeHoverPaint : wedgePaint);
            canvas.drawArc(outerRect, startDeg, 45f, true, strokePaint);

            double midRad = Math.toRadians(startDeg + 22.5f);
            float labelR = (innerR + outerR) * 0.56f;
            float lx = cx + (float) Math.cos(midRad) * labelR;
            float ly = cy + (float) Math.sin(midRad) * labelR + dp(4);
            textPaint.setColor(active ? 0xFF141518 : 0xFFECEEF2);
            canvas.drawText(labels[i], lx, ly, textPaint);
        }

        canvas.drawCircle(cx, cy, innerR, centerPaint);
        canvas.drawCircle(cx, cy, innerR, strokePaint);
        canvas.drawText("×", cx, cy + dp(4), subTextPaint);
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        float x = event.getX();
        float y = event.getY();
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_MOVE: {
                int h = hitWedge(x, y);
                if (h != hovered) {
                    hovered = h;
                    invalidate();
                }
                return true;
            }
            case MotionEvent.ACTION_UP: {
                int sel = hitWedge(x, y);
                setVisibility(View.GONE);
                hovered = -1;
                if (sel >= 0 && listener != null) {
                    listener.onItemSelected(sel, triggerX, triggerY);
                } else if (listener != null) {
                    listener.onDismissed();
                }
                return true;
            }
            case MotionEvent.ACTION_CANCEL:
                dismiss();
                return true;
            default:
                return true;
        }
    }

    private float dp(float v) {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics());
    }

    private float sp(float v) {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, v, getResources().getDisplayMetrics());
    }
}
