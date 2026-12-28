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
    public static native void setTransformSpace(int space);
    public static native void setUpAxis(int axis);
    public static native void setSnapSettings(boolean enabled, float moveStep, float rotDeg, float scaleStep);
    public static native void setMultiSelectMode(boolean enabled);

    public static native void setCameraPreset(int preset);
    public static native void toggleOrtho();
    public static native void toggleGrid();
    public static native void cycleLight();
    public static native void frameAll();

    public static native void addPrimitive(int kind);
    public static native void selectObject(int id);
    public static native void toggleSelectObject(int id);
    public static native void selectAllAction(int mode);
    public static native void toggleVisibility(int id);
    public static native void toggleLock(int id);
    public static native String renameObject(int id, String newName);

    public static native String setTransformNumeric(
            float px, float py, float pz,
            float rx, float ry, float rz,
            float sx, float sy, float sz
    );
    public static native String applyTransforms(boolean applyLoc, boolean applyRot, boolean applyScale);
    public static native String parentSelectedToActive();
    public static native String clearParentSelected();

    public static native int addCollection(String name);
    public static native String renameCollection(int colId, String newName);
    public static native String deleteCollection(int colId);
    public static native void toggleCollectionVisibility(int colId);
    public static native void toggleCollectionLock(int colId);
    public static native void cycleCollectionColor(int colId);
    public static native String moveSelectedToCollection(int colId);

    public static native String cursorAction(int action);
    public static native void placeCursorAtScreen(float x, float y);
    public static native String clipboardAction(int action);
    public static native String measureAction(int action);

    public static native byte[] saveProjectBrs();
    public static native String loadProjectBrs(byte[] bytes);

    public static native String editAction(int action);
    public static native void pushMaterialUndo();
    public static native void setMaterial(float r, float g, float b, float metallic, float roughness);

    public static native String setInteractionMode(int mode);
    public static native void setEditElement(int elem);
    public static native void setProportionalEdit(boolean enabled, float radius, int falloff);
    public static native String bmeshSelectAction(int action);
    public static native String bmeshOp(int op, float param1, int param2);

    public static native String booleanOp(int op);
    public static native String addCurve(int kind, float bevelRadius, int resolution);
    public static native String updateActiveCurve(float bevelRadius, int resolution, boolean closed);
    public static native String convertCurveToMesh();
    public static native String addProcedural(int kind);
    public static native String addText3d(String text, float size, float depth, float bevel);
    public static native String spinLathe(int segments, float angleDeg);

    public static native String addModifier(int kind);
    public static native String modifierAction(int modId, int action);
    public static native String updateModifier(int modId, float p1, float p2, int count, int subMode, int flags);

    public static native void setSculptBrush(int brush);
    public static native void setSculptSettings(
            float radius, float strength, boolean invert,
            boolean symX, boolean symY, boolean symZ,
            int radial, boolean dyntopo, boolean usePressure, boolean palmReject
    );
    public static native boolean onSculptTouch(int phase, float x, float y, float pressure, float tilt, boolean invert);
    public static native String sculptMaskAction(int action);
    public static native String sculptVoxelRemesh(int resolution);

    public static native String uvUnwrap(int method);
    public static native String uvPack(float margin);
    public static native String uvTransform(float du, float dv, float rotDeg, float scale);
    public static native void setUvChecker(boolean enabled);
    public static native String seamAction(int action);
    public static native String uvChannelAction(int action);
    public static native String getUvLayoutJson();

    public static native void setPaintSettings(
            float r, float g, float b, float radius, float strength,
            int blend, int alpha, int tool,
            boolean symX, boolean symY, boolean symZ, boolean usePressure
    );
    public static native boolean onPaintTouch(int phase, float x, float y, float pressure);
    public static native String paintFillAll();
    public static native String bakeTexture(int kind, int size);

    public static native void undo();
    public static native void redo();
    public static native void onTrimMemory(int level);

    public static native String importFile(String fileName, byte[] bytes);
    public static native String exportObj();
    public static native String getStateJson();
}
