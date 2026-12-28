package com.blenderrs.app;

public final class NativeBridge {
    static {
        System.loadLibrary("blender_mobile_rs");
    }

    private NativeBridge() {}

    public static native void onSurfaceCreated();
    public static native void onSurfaceChanged(int width, int height);
    public static native void onDrawFrame();

    public static native void onTouchDown(float x, float y);
    public static native void onTouchMove(float x, float y);
    public static native void onTouchUp(float x, float y);
    public static native void onTouchTwoFinger(float x1, float y1, float x2, float y2, boolean start);
    public static native void onTouchTwoFingerEnd();

    public static native void setShadingMode(int mode);
    public static native void setToolMode(int mode);
    public static native void setAxisConstraint(int axis);
    public static native void setCameraPreset(int preset);
    public static native void toggleOrtho();
    public static native void toggleGrid();
    public static native void cycleLight();
    public static native void frameAll();

    public static native void addPrimitive(int kind);
    public static native void selectObject(int id);
    public static native void toggleVisibility(int id);
    public static native String editAction(int action);
    public static native void pushMaterialUndo();
    public static native void setMaterial(float r, float g, float b, float metallic, float roughness);

    public static native void undo();
    public static native void redo();
    public static native void onTrimMemory(int level);

    public static native String importFile(String fileName, byte[] bytes);
    public static native String exportObj();
    public static native String getStateJson();
}
