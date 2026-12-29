package com.blenderrs.app;

import android.content.Context;
import android.opengl.GLSurfaceView;
import android.os.Handler;
import android.os.Looper;
import android.view.MotionEvent;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

public class BlenderGLSurfaceView extends GLSurfaceView {
    public interface LongPressListener {
        void onLongPress(float x, float y);
    }

    private static final long LONG_PRESS_MS = 440L;
    private static final long DOUBLE_TAP_MS = 280L;

    private boolean twoFingerActive = false;
    private boolean longPressTriggered = false;
    private float downX = 0f;
    private float downY = 0f;
    private long lastTapUpTime = 0L;
    private float lastTapX = 0f;
    private float lastTapY = 0f;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private Runnable onInteractionFinished;
    private Runnable onDoubleTap;
    private LongPressListener onLongPress;
    private SelectionOverlayView overlayView;
    private int currentTool = 1;
    private int interactionMode = 0; // 0=Object, 1=Edit, 2=Sculpt
    private boolean palmReject = true;
    private boolean stylusActiveInGesture = false;
    private boolean sculptStrokeActive = false;
    private boolean weightPaintActive = false;

    private final Runnable longPressRunnable = () -> {
        if (!twoFingerActive && interactionMode != 2 && currentTool < SelectionOverlayView.TOOL_BOX) {
            longPressTriggered = true;
            if (onLongPress != null) {
                onLongPress.onLongPress(downX, downY);
            }
        }
    };

    public BlenderGLSurfaceView(Context context) {
        super(context);
        setEGLContextClientVersion(3);
        setEGLConfigChooser(8, 8, 8, 8, 24, 0);
        setPreserveEGLContextOnPause(true);
        setRenderer(new Renderer() {
            @Override
            public void onSurfaceCreated(GL10 gl, EGLConfig config) {
                NativeBridge.onSurfaceCreated();
            }

            @Override
            public void onSurfaceChanged(GL10 gl, int width, int height) {
                NativeBridge.onSurfaceChanged(width, height);
            }

            @Override
            public void onDrawFrame(GL10 gl) {
                NativeBridge.onDrawFrame();
            }
        });
        setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
    }

    public void setOverlayView(SelectionOverlayView view) {
        this.overlayView = view;
    }

    public void setCurrentTool(int tool) {
        this.currentTool = tool;
    }

    public void setInteractionMode(int mode) {
        this.interactionMode = mode;
    }

    public void setWeightPaintActive(boolean active) {
        this.weightPaintActive = active;
    }

    public void setPalmReject(boolean enabled) {
        this.palmReject = enabled;
    }

    public void setOnInteractionFinished(Runnable cb) {
        this.onInteractionFinished = cb;
    }

    public void setOnDoubleTap(Runnable cb) {
        this.onDoubleTap = cb;
    }

    public void setOnLongPressListener(LongPressListener listener) {
        this.onLongPress = listener;
    }

    public void queueRenderAction(Runnable action) {
        queueEvent(action);
        requestRender();
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        int count = event.getPointerCount();

        if (count >= 2) {
            // Palm rejection: ignore accidental second finger while actively sculpting with a stylus
            if (interactionMode == 2 && palmReject && stylusActiveInGesture) {
                return true;
            }
            handler.removeCallbacks(longPressRunnable);
            if (overlayView != null) overlayView.clear();
            final float x1 = event.getX(0);
            final float y1 = event.getY(0);
            final float x2 = event.getX(1);
            final float y2 = event.getY(1);
            final boolean start = !twoFingerActive || action == MotionEvent.ACTION_POINTER_DOWN;
            twoFingerActive = true;
            sculptStrokeActive = false;
            longPressTriggered = false;
            queueRenderAction(() -> NativeBridge.onTouchTwoFinger(x1, y1, x2, y2, start));
            return true;
        }

        final float x = event.getX(0);
        final float y = event.getY(0);
        final int toolType = event.getToolType(0);
        final boolean isStylus = toolType == MotionEvent.TOOL_TYPE_STYLUS || toolType == MotionEvent.TOOL_TYPE_ERASER;
        final boolean isEraser = toolType == MotionEvent.TOOL_TYPE_ERASER;
        final float pressure = isStylus ? Math.max(0.1f, Math.min(1.0f, event.getPressure(0))) : 0.85f;
        final float tilt = isStylus ? Math.max(0f, Math.min(1.5f, event.getAxisValue(MotionEvent.AXIS_TILT, 0))) : 0f;

        if (weightPaintActive || interactionMode == 2 || interactionMode == 3 || interactionMode == 4) {
            final boolean isWp = weightPaintActive;
            final boolean isPaint = interactionMode == 3 || interactionMode == 4;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    twoFingerActive = false;
                    stylusActiveInGesture = isStylus;
                    downX = x;
                    downY = y;
                    queueRenderAction(() -> {
                        boolean hit = isWp
                                ? NativeBridge.onWeightPaintTouch(0, x, y, pressure)
                                : isPaint
                                ? NativeBridge.onPaintTouch(0, x, y, pressure)
                                : NativeBridge.onSculptTouch(0, x, y, pressure, tilt, isEraser);
                        sculptStrokeActive = hit;
                        if (!hit) {
                            NativeBridge.onTouchDown(x, y);
                        }
                    });
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (!twoFingerActive) {
                        queueRenderAction(() -> {
                            if (sculptStrokeActive) {
                                if (isWp) {
                                    NativeBridge.onWeightPaintTouch(1, x, y, pressure);
                                } else if (isPaint) {
                                    NativeBridge.onPaintTouch(1, x, y, pressure);
                                } else {
                                    NativeBridge.onSculptTouch(1, x, y, pressure, tilt, isEraser);
                                }
                            } else {
                                NativeBridge.onTouchMove(x, y);
                            }
                        });
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    stylusActiveInGesture = false;
                    final boolean wasTwo = twoFingerActive;
                    twoFingerActive = false;
                    queueRenderAction(() -> {
                        if (wasTwo) {
                            NativeBridge.onTouchTwoFingerEnd();
                        } else if (sculptStrokeActive) {
                            if (isWp) {
                                NativeBridge.onWeightPaintTouch(2, x, y, pressure);
                            } else if (isPaint) {
                                NativeBridge.onPaintTouch(2, x, y, pressure);
                            } else {
                                NativeBridge.onSculptTouch(2, x, y, pressure, tilt, isEraser);
                            }
                            sculptStrokeActive = false;
                        } else {
                            NativeBridge.onTouchUp(x, y);
                        }
                        if (onInteractionFinished != null) {
                            post(onInteractionFinished);
                        }
                    });
                    return true;
                default:
                    return super.onTouchEvent(event);
            }
        }

        boolean isGesture = currentTool >= SelectionOverlayView.TOOL_BOX;

        switch (action) {
            case MotionEvent.ACTION_DOWN:
                twoFingerActive = false;
                longPressTriggered = false;
                downX = x;
                downY = y;
                handler.removeCallbacks(longPressRunnable);
                if (isGesture) {
                    if (overlayView != null) overlayView.begin(currentTool, x, y);
                } else {
                    handler.postDelayed(longPressRunnable, LONG_PRESS_MS);
                }
                queueRenderAction(() -> NativeBridge.onTouchDown(x, y));
                return true;

            case MotionEvent.ACTION_MOVE:
                if (longPressTriggered) {
                    return true;
                }
                if (Math.hypot(x - downX, y - downY) > 18.0) {
                    handler.removeCallbacks(longPressRunnable);
                }
                if (!twoFingerActive) {
                    if (isGesture && overlayView != null) {
                        overlayView.update(x, y);
                    }
                    queueRenderAction(() -> NativeBridge.onTouchMove(x, y));
                }
                return true;

            case MotionEvent.ACTION_POINTER_UP:
                handler.removeCallbacks(longPressRunnable);
                if (overlayView != null) overlayView.clear();
                if (twoFingerActive && count <= 2) {
                    twoFingerActive = false;
                    queueRenderAction(NativeBridge::onTouchTwoFingerEnd);
                }
                return true;

            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                handler.removeCallbacks(longPressRunnable);
                if (overlayView != null) overlayView.clear();
                final boolean wasTwo = twoFingerActive;
                final boolean wasLong = longPressTriggered;
                twoFingerActive = false;
                longPressTriggered = false;

                if (wasLong) {
                    return true;
                }

                // Double-tap frames selected/all
                if (!isGesture && action == MotionEvent.ACTION_UP && !wasTwo && Math.hypot(x - downX, y - downY) < 20.0) {
                    long now = System.currentTimeMillis();
                    if (now - lastTapUpTime < DOUBLE_TAP_MS && Math.hypot(x - lastTapX, y - lastTapY) < 52.0) {
                        lastTapUpTime = 0L;
                        if (onDoubleTap != null) {
                            onDoubleTap.run();
                        }
                        return true;
                    }
                    lastTapUpTime = now;
                    lastTapX = x;
                    lastTapY = y;
                }

                queueRenderAction(() -> {
                    if (wasTwo) {
                        NativeBridge.onTouchTwoFingerEnd();
                    } else {
                        NativeBridge.onTouchUp(x, y);
                    }
                    if (onInteractionFinished != null) {
                        post(onInteractionFinished);
                    }
                });
                return true;
            default:
                return super.onTouchEvent(event);
        }
    }
}
