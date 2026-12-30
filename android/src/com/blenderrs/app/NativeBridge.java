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

    public static native void setMaterialPbr(
            float er, float eg, float eb, float eStr,
            float ao, float normStr,
            float alpha, int alphaMode, float cutoff,
            int procKind, float procScale, float r2, float g2, float b2
    );
    public static native String applyMaterialPreset(int presetId);
    public static native String materialSlotAction(int action, String name);
    public static native String setShaderGraphPreset(int presetId);
    public static native String getShaderGraphJson();
    public static native String loadImageTexture(int slot, int width, int height, byte[] rgba);
    public static native String loadHdrEnv(byte[] bytes);
    public static native String addLight(int kind);
    public static native String updateActiveLight(
            float r, float g, float b, float intensity,
            float range, float spotDeg, float areaSize, boolean castShadows
    );
    public static native void setEnvSettings(
            int envMode, float sunElev, float sunAzim, float turbidity, float exposure
    );
    public static native void setPostProcess(
            boolean shadowOn, int shadowRes, boolean shadowCatcher,
            int toneMap, float exposure,
            boolean bloomOn, float bloomStr,
            boolean ssaoOn, float ssaoStr,
            float vignette, boolean fxaa,
            float cbR, float cbG, float cbB
    );

    public static native byte[] exportAsset(
            int format, boolean selectedOnly, boolean applyMods, float scaleUnit, boolean zUp
    );
    public static native String importGltfBundle(String mainName, byte[] mainBytes, byte[] packedExtras);
    public static native String inspectPrint3d(float scaleToMeters);

    // Phase 12 (v1.3): Rigging, Skinning, Weight Paint, IK & Pose Library
    public static native String addArmatureObject();
    public static native String armatureAddBone();
    public static native String armatureDeleteBone();
    public static native String armatureSelectBone(int idx);
    public static native String armatureSetPose(
            float lx, float ly, float lz,
            float rxDeg, float ryDeg, float rzDeg,
            float sx, float sy, float sz
    );
    public static native String armatureSetXray(boolean on);
    public static native String armatureResetPose();
    public static native String parentAutoWeights();
    public static native String weightPaintEnable(boolean on);
    public static native void setWeightBrush(float radius, float strength, boolean subtract);
    public static native boolean onWeightPaintTouch(int phase, float x, float y, float pressure);
    public static native String weightNormalize();
    public static native String solveIkToCursor(int chain);
    public static native String poseSave(String name);
    public static native String poseApply(int idx);
    public static native String poseDelete(int idx);

    // Phase 13 (v1.4): Camera Objects, Timeline, Keyframes & Graph Editor
    public static native String addCameraObject();
    public static native String updateActiveCamera(float focal, boolean dof, float focus, float fstop);
    public static native String setCameraView(boolean on);
    public static native String cycleCamera();
    public static native void setSafeFrames(boolean on);
    public static native void animSetFrame(float frame);
    public static native float animTick(float dtMs);
    public static native void animSetPlaying(boolean on);
    public static native void animSetConfig(int fps, int start, int end, boolean looping, boolean autokey);
    public static native String insertKeyframe(int kind);
    public static native String deleteKeyframe();
    public static native String animSetInterp(int interp);
    public static native String animClearSelected();
    public static native String getGraphJson();

    // Phase 14 (v1.5): Simulation & Procedural Generation
    public static native String addTerrainObject(int segs, float height, int seed);
    public static native String sculptTerrainAtCursor(float radius, float strength);
    public static native void setTerrainBrushRaise(boolean raise);
    public static native String runGeoNodesLite(int count, float noiseAmp, int seed);
    public static native String scatterActiveObject(int count, float radius, int seed);
    public static native String addRigidBodyActive(boolean isStatic);
    public static native int stepRigidBodies(float dt);
    public static native String bakeRigidToKeyframes(int frames);
    public static native String addClothObject();
    public static native String stepClothSims(int steps);

    // Phase 15 (v1.6): CPU Path Tracer, Compositor & Desktop Bridge
    public static native void setCompositor(float exposure, float contrast, float saturation, float bloom, float denoise);
    public static native byte[] renderPathTracePng(int width, int height, int samples, boolean transparentBg);
    public static native String sendToDesktopBridge(String hostPort, boolean asBrs);

    // Phase 16 (v2.0): Safe Scripting DSL & Local Asset Browser
    public static native String runScript(String script);
    public static native String getScriptPreset(int index);
    public static native String spawnAssetPreset(int index);
    public static native void resetScene();

    // v2.1.0 & v2.2.0: glTF Skins + Animated GLB, PNG Seq ZIP, GPU Instancing, 2-way Bridge
    public static native byte[] exportAnimatedGlb();
    public static native byte[] exportPngSequenceZip(int width, int height, int frames, int samples);
    public static native String scatterGpuInstanced(int count, float radius, int seed);
    public static native byte[] bridgeRequestRender(String hostPort);

    // v2.3.0: Persistent User Asset Library, Undo Cap & Split View Preview
    public static native byte[] exportActiveAssetBytes();
    public static native String importAssetBytes(byte[] data);
    public static native void setUndoCap(int maxKeep);
    public static native byte[] renderSplitViewPng(int viewPreset, int width, int height);

    // v3.0.0: Vulkan Runtime Probe & Parallel Compute Kernels
    public static native String probeVulkanCaps();
    public static native String setGfxBackend(int backendId);
    public static native String runComputeKernel(int kind);

    // v3.1.0 & v3.2.0: glTF Rigged & Animated GLB Import
    public static native String importRiggedGlb(byte[] data);

    // v3.5.0: Vulkan GPU vs CPU Compute Benchmark
    public static native String runComputeBenchmark();

    // v3.6.0: Live Shader Graph -> GLSL ES 3.0 compiler
    public static native String getShaderGraphGlsl();

    // v3.8.0 & v3.9.0: Mirror Weight Paint & Bone Constraints
    public static native String weightMirrorX();
    public static native String addBoneConstraint(int kind, float influence);
    public static native String clearBoneConstraints();

    // v4.1.0: Lighting Rig Presets
    public static native String applyLightingRig(int preset);

    // v4.3.0: Texture Paint Filters (Mirror X, Blur, Invert)
    public static native String paintTextureFilter(int action);

    // v4.4.0 & v4.5.0: Shape Keys (Morph Targets), Colliders & Particle Burst
    public static native String addShapeKey(String name);
    public static native String setShapeKeyWeight(int index, float weight);
    public static native String clearShapeKeys();
    public static native String setActiveCollider(int shapeId);
    public static native String spawnParticleBurst(int count);

    // v4.6.0 & v4.7.0: Multiresolution, Retopo Snap & Auto-Rig Humanoid
    public static native String sculptMultiresSubdivide();
    public static native String sculptRetopoSnap();
    public static native String addHumanoidArmature();

    // v4.8.0 & v4.9.0: NLA Action Clips & Turntable 360° Showcase
    public static native String saveNlaClip(String name);
    public static native String applyNlaClip(int index, float offsetFrames);
    public static native String clearNlaClips();
    public static native String bakeTurntableKeyframes(int frames);

    // v5.0.0 & v5.1.0: GeoNodes Core Presets & PBR Bundle ZIP Export
    public static native String runGeoNodesPreset(int preset);
    public static native byte[] exportPbrBundleZip();

    // v5.2.0 & v5.3.0: Multi-channel PBR Maps ZIP & Path Tracer AOV Passes
    public static native byte[] exportBakedPbrMapsZip(int size);
    public static native byte[] renderAovPng(int pass, int width, int height);

    // v5.4.0 & v5.5.0: OpenUSD (USDA) & .bpack Shareable Package Export
    public static native String exportUsda();
    public static native byte[] exportBpackZip();

    // v5.6.0 & v5.7.0: Fluid Water Waves & Color Management Presets
    public static native String addFluidSurface();
    public static native String stepFluidRipples(float dt);
    public static native String setColorManagement(int mode);

    // v5.8.0 & v5.9.0: Cinematic Post Presets & Studio Diagnostics
    public static native String setCinematicPreset(int preset);
    public static native String getStudioDiagnostics();

    // v6.0.0: Desktop Bridge v2 Live-Sync & Blender bpy Export
    public static native String exportDesktopBridgeV2Json();
    public static native String exportBlenderSyncPy();

    // v6.6.0 & v6.7.0: Viewport Camera FOV Preference
    public static native float setCameraFov(float fovDeg);

    // v6.8.0: Texture Paint Layers (Multiply / Add / Overlay / Grain)
    public static native String paintLayerOp(int op);

    // v7.1.0: Visual Compositor Node Chain
    public static native String applyCompositorChain(
            boolean bloom, boolean ssao, boolean fxaa, boolean vignette, float exposure, int toneMap);

    // v7.2.0: Hair Curves & Soft Body Bounce
    public static native String addHairCurves(int strands, float length);
    public static native String applySoftBodyBounce(float intensity);

    // v7.4.0: Viewport Style (0=Blender, 1=Roblox Studio)
    public static native String setViewportStyle(int style);

    public static native void undo();
    public static native void redo();
    public static native void onTrimMemory(int level);

    public static native String importFile(String fileName, byte[] bytes);
    public static native String exportObj();
    public static native String getStateJson();
}
