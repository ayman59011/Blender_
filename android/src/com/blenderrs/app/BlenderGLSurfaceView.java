package com.blenderrs.app;

import android.content.Context;
import android.opengl.GLSurfaceView;
import android.view.MotionEvent;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

public class BlenderGLSurfaceView extends GLSurfaceView {
    private boolean twoFingerActive = false;
    private Runnable onInteractionFinished;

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
        setRenderMode(GLSurfaceView.RENDERMODE_CONTINUOUSLY);
    }

    public void setOnInteractionFinished(Runnable cb) {
        this.onInteractionFinished = cb;
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        int count = event.getPointerCount();

        if (count >= 2) {
            final float x1 = event.getX(0);
            final float y1 = event.getY(0);
            final float x2 = event.getX(1);
            final float y2 = event.getY(1);
            final boolean start = !twoFingerActive || action == MotionEvent.ACTION_POINTER_DOWN;
            twoFingerActive = true;
            queueEvent(() -> NativeBridge.onTouchTwoFinger(x1, y1, x2, y2, start));
            return true;
        }

        final float x = event.getX(0);
        final float y = event.getY(0);

        switch (action) {
            case MotionEvent.ACTION_DOWN:
                twoFingerActive = false;
                queueEvent(() -> NativeBridge.onTouchDown(x, y));
                return true;

            case MotionEvent.ACTION_MOVE:
                if (!twoFingerActive) {
                    queueEvent(() -> NativeBridge.onTouchMove(x, y));
                }
                return true;

            case MotionEvent.ACTION_POINTER_UP:
                if (twoFingerActive && count <= 2) {
                    twoFingerActive = false;
                    queueEvent(NativeBridge::onTouchTwoFingerEnd);
                }
                return true;

            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                final boolean wasTwo = twoFingerActive;
                twoFingerActive = false;
                queueEvent(() -> {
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
