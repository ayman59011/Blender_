package com.blenderrs.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Spinner;
import android.widget.ArrayAdapter;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;

public class MainActivity extends Activity {
    private static final int REQ_IMPORT = 1001;
    private static final int REQ_EXPORT_OBJ = 1002;
    private static final int REQ_SAVE_BRS = 1003;
    private static final int REQ_OPEN_BRS = 1004;
    private static final int REQ_IMPORT_TEX = 1005;
    private static final int REQ_IMPORT_NORM = 1006;
    private static final int REQ_IMPORT_HDR = 1007;
    private static final int REQ_SAVE_ASSET = 1008;
    private static final int REQ_IMPORT_FOLDER = 1009;
    private static final int REQ_IMPORT_RIGGED_GLB = 1010;
    private byte[] pendingExportAsset = null;
    private String pendingExportName = "scene.glb";

    private static final int COL_PANEL = 0xDC222428;
    private static final int COL_PANEL_BORDER = 0xFF3A3E46;
    private static final int COL_BTN = 0xFF30333A;
    private static final int COL_ORANGE = 0xFFFF8C1A;
    private static final int COL_ACTIVE_BG = 0xFF4F3418;
    private static final int COL_SEC_BG = 0xFF3D2E20;
    private static final int COL_TEXT = 0xFFECEEF2;
    private static final int COL_MUTED = 0xFF9EA5B1;
    private static final int COL_RED = 0xFFE54B4B;
    private static final int COL_GREEN = 0xFF56C956;
    private static final int COL_BLUE = 0xFF4C8DF5;
    private static final int COL_CYAN = 0xFF2CE3F5;

    // Guards against re-showing recovery dialog on Activity.recreate() (AR/EN toggle)
    private static boolean sessionInitialized = false;

    private BlenderGLSurfaceView glView;
    private SelectionOverlayView selectionOverlay;
    private GreasePencilView greasePencilView;
    private LinearLayout greasePencilBar;
    private PieMenuView pieMenu;
    private LinearLayout rightDrawer;
    private LinearLayout outlinerList;
    private LinearLayout editRailGroup;
    private LinearLayout editModeSection;
    private LinearLayout advancedSection;
    private LinearLayout activeCurveSection;
    private LinearLayout modifierSection;
    private LinearLayout modifiersList;
    private LinearLayout sculptSection;
    private LinearLayout uvSection;
    private LinearLayout paintSection;
    private int activeWorkspace = 0; // 0=All, 1=Layout, 2=Model, 3=Sculpt, 4=UV/Paint, 5=Shading, 6=Rig/Anim, 7=Render
    private final TextView[] workspaceBtns = new TextView[8];
    private LinearLayout wsLayoutGroup;
    private LinearLayout wsV2Section;
    private LinearLayout wsMaterialGroup;
    private LinearLayout wsAssetIo, wsRig, wsAnimCam, wsSimProc, wsRenderBridge;
    private LinearLayout uvOverlayPanel;
    private UvEditorView uvEditorView;
    private TextView hudPill;
    private TextView statusText;
    private TextView statsText;
    private TextView transformReadout;
    private TextView editStatsBadge;
    private TextView sculptStatsBadge;
    private TextView uvStatsBadge;

    private TextView modeToggleBtn;
    private TextView uvToggleBtn;
    private TextView propRailBtn;
    private TextView orthoBtn;
    private TextView upAxisBtn;
    private TextView gridBtn;
    private TextView snapBtn;
    private TextView spaceBtn;
    private TextView multiBtn;
    private TextView undoBtn;
    private TextView redoBtn;
    private TextView panelToggleBtn;

    private final TextView[] shadingBtns = new TextView[6];
    private final TextView[] toolBtns = new TextView[9];
    private final TextView[] axisBtns = new TextView[4];
    private final TextView[] filterBtns = new TextView[3];
    private final TextView[] editElemBtns = new TextView[3];
    private final TextView[] falloffBtns = new TextView[4];
    private final TextView[] brushBtns = new TextView[12];
    private final TextView[] symBtns = new TextView[4]; // X, Y, Z, Rad
    private final TextView[] paintToolBtns = new TextView[5];
    private final TextView[] paintBlendBtns = new TextView[4];
    private final TextView[] paintAlphaBtns = new TextView[4];
    private final TextView[] paintSymBtns = new TextView[3];

    private CheckBox uvCheckerBox;
    private SeekBar paintRadiusBar;
    private SeekBar paintStrengthBar;
    private CheckBox paintPressureBox;

    // v1.0 PBR & Shader Graph + v1.1 Lights/Env/Post-Process
    private LinearLayout shaderOverlayPanel;
    private ShaderGraphView shaderGraphView;
    private TextView shdToggleBtn;
    private LinearLayout pbrSection;
    private LinearLayout lightsEnvSection;
    private LinearLayout activeLightSection;
    private TextView matSlotBadge;
    private TextView envStatsBadge;
    private final TextView[] procBtns = new TextView[7];
    private final TextView[] alphaModeBtns = new TextView[3];
    private final TextView[] envModeBtns = new TextView[4];
    private final TextView[] toneModeBtns = new TextView[3];
    private final TextView[] shadowResBtns = new TextView[3];
    private SeekBar pbrEmBar, pbrAlphaBar, pbrNormBar;
    private SeekBar lightIntBar, sunElevBar, sunAzimBar, expBar;
    private CheckBox shadowOnBox, catcherBox, bloomBox, ssaoBox, fxaaBox;

    // v1.3 Rigging & Skinning + v1.4 Animation, Timeline & Cameras
    private LinearLayout homeScreenOverlay;
    private View topBarView;
    private View leftRailView;
    private View bottomBarView;
    private int safeTopPx = 0, safeBottomPx = 0;
    private LinearLayout graphOverlayPanel;
    private GraphEditorView graphEditorView;
    private TextView graphToggleBtn;
    private LinearLayout timelineBar;
    private TextView tlPlayBtn, tlFrameLabel, tlLoopBtn, tlAutoBtn, tlFpsBtn;
    private SeekBar tlScrubBar;
    private TextView rigInfoLabel, rigXrayBtn, rigWpBtn, rigWpSubBtn, camViewBtn, camSafeBtn;
    private SeekBar boneRotXBar, boneRotYBar, boneRotZBar, camFocalBar;
    private LinearLayout poseListBox;
    private boolean curIsArm = false, curArmXray = true, curSkinned = false, curWpOn = false, curWpSub = false;
    private int curActiveBone = 0, curBoneCount = 0;
    private float curBoneRx = 0f, curBoneRy = 0f, curBoneRz = 0f;
    private float curWpRad = 0.35f, curWpStr = 0.5f;
    private boolean curIsCam = false, curCamView = false, curSafeFrames = true, curCamDof = false;
    private float curCamFocal = 50f, curCamFocus = 6f, curCamFstop = 2.8f;
    private float curAnimFrame = 1f;
    private int curAnimStart = 1, curAnimEnd = 120, curAnimFps = 24, curAnimInterp = 2;
    private boolean curAnimPlaying = false, curAnimLoop = true, curAnimAuto = false;
    private long lastAnimTickMs = 0L;
    private final android.os.Handler animHandler = new android.os.Handler(android.os.Looper.getMainLooper());
    private final Runnable animTickRunnable = new Runnable() {
        @Override
        public void run() {
            if (!curAnimPlaying || glView == null) return;
            long now = android.os.SystemClock.uptimeMillis();
            final float dt = lastAnimTickMs == 0L ? 16f : Math.min(100f, (float) (now - lastAnimTickMs));
            lastAnimTickMs = now;
            glView.queueEvent(() -> {
                final float nf = NativeBridge.animTick(dt);
                if (nf >= 0f) {
                    glView.requestRender();
                    runOnUiThread(() -> {
                        curAnimFrame = nf;
                        if (tlFrameLabel != null) tlFrameLabel.setText(String.format("F%d", Math.round(nf)));
                        if (tlScrubBar != null) {
                            updatingSliders = true;
                            tlScrubBar.setProgress(Math.max(0, Math.min(Math.max(1, curAnimEnd - curAnimStart), Math.round(nf) - curAnimStart)));
                            updatingSliders = false;
                        }
                        if (graphOverlayPanel != null && graphOverlayPanel.getVisibility() == View.VISIBLE) {
                            refreshGraphEditor();
                        }
                    });
                }
            });
            if (curAnimPlaying) animHandler.postDelayed(this, 33L);
        }
    };

    private float[] curPbrEm = new float[]{1f, 0.45f, 0.15f};
    private float curPbrEmStr = 0f, curPbrAo = 1f, curPbrNormStr = 0f, curPbrAlpha = 1f, curPbrCutoff = 0.5f, curPbrProcScale = 6f;
    private int curPbrAlphaMode = 0, curPbrProc = 0, curShaderPreset = 0;
    private float[] curPbrC2 = new float[]{0.20f, 0.24f, 0.30f};
    private boolean curIsLight = false, curLightShadows = true;
    private float[] curLightColor = new float[]{1f, 0.95f, 0.85f};
    private float curLightIntensity = 8f, curLightRange = 14f, curSpotDeg = 36f, curAreaSize = 2.2f;
    private int curEnvMode = 0, curShadowRes = 1024, curToneMap = 1;
    private float curSunElev = 34f, curSunAzim = 42f, curTurbidity = 2.4f, curSkyExp = 1.0f;
    private boolean curShadowOn = true, curCatcher = false, curBloomOn = false, curSsaoOn = false, curFxaaOn = true;
    private float curPpExp = 1.05f, curBloomStr = 0.35f, curSsaoStr = 0.45f, curVig = 0.22f;
    private boolean curUvChecker = false;
    private float[] curPaintColor = new float[]{0.95f, 0.42f, 0.14f};
    private float curPaintRadius = 0.45f;
    private float curPaintStrength = 0.75f;
    private int curPaintBlend = 0;
    private int curPaintAlpha = 0;
    private int curPaintTool = 0;
    private boolean curPaintSymX = true;
    private boolean curPaintSymY = false;
    private boolean curPaintSymZ = false;
    private boolean curPaintPressure = true;

    private SeekBar sculptRadiusBar;
    private SeekBar sculptStrengthBar;
    private CheckBox sculptInvertBox;
    private CheckBox sculptDyntopoBox;
    private CheckBox sculptPressureBox;
    private CheckBox sculptPalmBox;
    private String lastModSignature = "";

    private CheckBox propCheckBox;
    private SeekBar propRadiusBar;
    private CheckBox curveClosedBox;
    private SeekBar curveBevelBar;
    private SeekBar curveResBar;
    private SeekBar metallicBar;
    private SeekBar roughnessBar;
    private boolean updatingSliders = false;
    private float[] curColor = new float[]{0.80f, 0.80f, 0.82f};
    private float curMetallic = 0.1f;
    private float curRoughness = 0.45f;

    // Latest cached engine state for dialogs and diffing
    private float[] curPos = new float[]{0f, 0.9f, 0f};
    private float[] curRotDeg = new float[]{0f, 0f, 0f};
    private float[] curScale = new float[]{1f, 1f, 1f};
    private int curShading = 1;
    private int curSpace = 0;
    private int curUpAxis = 0;
    private int curMode = 0;
    private int curEditElem = 2;
    private boolean curPropEnabled = false;
    private float curPropRadius = 1.25f;
    private int curPropFalloff = 0;
    private boolean curHasCurve = false;
    private float curCurveBevel = 0.14f;
    private int curCurveRes = 24;
    private boolean curCurveClosed = false;
    private int curSculptBrush = 0;
    private float curSculptRadius = 0.65f;
    private float curSculptStrength = 0.45f;
    private boolean curSculptInvert = false;
    private boolean curSymX = true;
    private boolean curSymY = false;
    private boolean curSymZ = false;
    private int curRadialSym = 1;
    private boolean curDyntopo = false;
    private boolean curUsePressure = true;
    private boolean curPalmReject = true;
    private int curRemeshRes = 20;
    private boolean curSnapEnabled = false;
    private float curSnapMove = 0.5f;
    private float curSnapRot = 15f;
    private float curSnapScale = 0.1f;
    private boolean curMultiSelect = false;

    private String searchQuery = "";
    private int outlinerFilter = 0; // 0=All, 1=Visible, 2=Selected
    private String lastOutlinerSignature = "";
    private String lastShownGlError = "";
    private JSONObject lastStateObj = null;

    private String pendingExportObj = null;
    private byte[] pendingSaveBrs = null;
    private boolean hasUnsavedChanges = false;

    // v6.1.0: Customizable Top/Side Toolbars, Smart Live Search & IME Insets
    private FrameLayout rootLayout;
    private ScrollView inspectorScroll;
    private LinearLayout inspectorContent;
    private int topBarLayout = 0;  // 0=Classic, 1=Compact 10
    private int topBarBg = 0;      // 0=Solid, 1=Glass, 2=None
    private int sideBarLayout = 0; // 0=Classic, 1=Compact 5
    private int sideBarBg = 0;     // 0=Solid, 1=Glass, 2=None
    private int sideBarPos = 0;    // 0=Left, 1=Right
    private int topCompactOpenGroup = -1;  // -1=None, 0=Mode/Panels, 1=Shading, 2=View
    private int sideCompactOpenGroup = -1; // -1=None, 0=Tool, 1=Axis
    private int imeBottomPx = 0;
    private final TextView[] topCompactGroupBtns = new TextView[3];
    private final String[] topCompactGroupLabels = {"OBJ", "Solid", "View"};
    private LinearLayout topCompactSubRow;
    private TextView compactSelBtn, compactAxisBtn;
    private LinearLayout compactSelList, compactAxisList;
    private Runnable pendingSearchJump;
    private int curTool = 0;
    private int curAxis = 0;
    // v6.5.0: Live Logs Console & dynamic light button state
    private final java.util.ArrayList<String> appLogs = new java.util.ArrayList<>();
    private String lastLoggedStatus = "";
    private int curLightCycle = 0;
    private int curViewportStyle = 0; // 0=Blender, 1=Roblox Studio
    private TextView topLightBtn;

    private static final float[][] COLOR_SWATCHES = new float[][]{
            {0.80f, 0.80f, 0.82f},
            {1.00f, 0.52f, 0.12f},
            {0.24f, 0.54f, 0.96f},
            {0.20f, 0.78f, 0.68f},
            {0.92f, 0.76f, 0.22f},
            {0.90f, 0.30f, 0.34f},
            {0.62f, 0.42f, 0.94f},
            {0.18f, 0.19f, 0.21f},
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Strings.load(this);
        recordLog("SYS", "App started · v6.5.0");
        final Thread.UncaughtExceptionHandler prevHandler = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            recordLog("ERR", "CRASH on " + t.getName() + ": " + e.toString());
            if (prevHandler != null) prevHandler.uncaughtException(t, e);
        });

        android.content.SharedPreferences uiPrefs = getSharedPreferences("bmrs_prefs", MODE_PRIVATE);
        topBarLayout = uiPrefs.getInt("top_bar_layout", 0);
        topBarBg = uiPrefs.getInt("top_bar_bg", 0);
        sideBarLayout = uiPrefs.getInt("side_bar_layout", 0);
        sideBarBg = uiPrefs.getInt("side_bar_bg", 0);
        sideBarPos = uiPrefs.getInt("side_bar_pos", 0);
        curViewportStyle = uiPrefs.getInt("viewport_style", 0);
        boolean skipHomeOnce = uiPrefs.getBoolean("skip_home_once", false);
        if (skipHomeOnce) {
            uiPrefs.edit().putBoolean("skip_home_once", false).apply();
        }

        FrameLayout root = new FrameLayout(this);
        rootLayout = root;
        root.setBackgroundColor(0xFF1F2023);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);

        // 1. Fullscreen OpenGL ES 3.0 viewport (always LTR for touch coordinates)
        glView = new BlenderGLSurfaceView(this);
        glView.setOnInteractionFinished(() -> {
            hasUnsavedChanges = true;
            syncState();
        });
        glView.setOnDoubleTap(() -> glView.queueRenderAction(NativeBridge::frameAll));
        glView.setOnLongPressListener((x, y) -> pieMenu.showAt(x, y));
        root.addView(glView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        // 1b. Screen-space Box / Lasso / Knife gesture overlay
        selectionOverlay = new SelectionOverlayView(this);
        glView.setOverlayView(selectionOverlay);
        root.addView(selectionOverlay, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        // 1c. v6.9.0: Grease Pencil 2D multi-frame onion-skin overlay
        greasePencilView = new GreasePencilView(this);
        root.addView(greasePencilView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        greasePencilBar = buildGreasePencilBar();
        greasePencilBar.setVisibility(View.GONE);
        root.addView(greasePencilBar);

        // 2. Top toolbar
        topBarView = buildTopBar();
        applyChromeDir(topBarView);
        root.addView(topBarView);

        // 3. Side tool rail (Left or Right)
        leftRailView = buildLeftRail();
        root.addView(leftRailView);

        // 4. Live floating HUD pill (drag angle / distance / measurement)
        hudPill = buildHudPill();
        root.addView(hudPill);

        // 5. Collapsible Inspector / Outliner drawer (opposite side of tool rail)
        rightDrawer = buildRightDrawer();
        applyChromeDir(rightDrawer);
        rightDrawer.setVisibility(View.GONE);
        FrameLayout.LayoutParams drawerLp = new FrameLayout.LayoutParams(dp(258), ViewGroup.LayoutParams.MATCH_PARENT);
        drawerLp.gravity = (sideBarPos == 1) ? Gravity.START : Gravity.END;
        drawerLp.topMargin = dp(56);
        drawerLp.bottomMargin = dp(86);
        drawerLp.leftMargin = dp(8);
        drawerLp.rightMargin = dp(8);
        root.addView(rightDrawer, drawerLp);

        // 6. Bottom telemetry bar
        bottomBarView = buildBottomBar();
        applyChromeDir(bottomBarView);
        root.addView(bottomBarView);

        // 6b. Floating 2D UV Editor window (v0.8)
        uvOverlayPanel = buildUvEditorPanel();
        uvOverlayPanel.setVisibility(View.GONE);
        root.addView(uvOverlayPanel);

        // 6c. Floating 2D Shader Node Graph window (v1.0)
        shaderOverlayPanel = buildShaderGraphPanel();
        shaderOverlayPanel.setVisibility(View.GONE);
        root.addView(shaderOverlayPanel);

        // 6d. Floating 2D Animation Graph Editor (v1.4)
        graphOverlayPanel = buildGraphEditorPanel();
        graphOverlayPanel.setVisibility(View.GONE);
        root.addView(graphOverlayPanel);

        // 6e. Interactive Timeline Bar (v1.4)
        timelineBar = buildTimelineBar();
        applyChromeDir(timelineBar);
        root.addView(timelineBar);

        // 7. Radial Pie Menu overlay (long-press viewport)
        pieMenu = new PieMenuView(this);
        pieMenu.setListener(new PieMenuView.Listener() {
            @Override
            public void onItemSelected(int index, float tx, float ty) {
                handlePieAction(index, tx, ty);
            }
            @Override
            public void onDismissed() {}
        });
        root.addView(pieMenu, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        // 8. Home / Welcome screen overlay (v3.0.1; skipped on in-editor language toggle)
        homeScreenOverlay = buildHomeScreen();
        applyChromeDir(homeScreenOverlay);
        homeScreenOverlay.setVisibility(skipHomeOnce ? View.GONE : View.VISIBLE);
        root.addView(homeScreenOverlay, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        // Display Cutout, System Bars & IME Keyboard safe-area alignment
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            int top = insets.getSystemWindowInsetTop();
            int bot = insets.getSystemWindowInsetBottom();
            int ime = 0;
            if (android.os.Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
                top = Math.max(top, insets.getDisplayCutout().getSafeInsetTop());
                bot = Math.max(bot, insets.getDisplayCutout().getSafeInsetBottom());
            }
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets sys = insets.getInsets(
                        android.view.WindowInsets.Type.systemBars() | android.view.WindowInsets.Type.displayCutout());
                android.graphics.Insets imeIns = insets.getInsets(android.view.WindowInsets.Type.ime());
                top = sys.top;
                bot = sys.bottom;
                ime = imeIns.bottom;
            } else {
                android.graphics.Rect r = new android.graphics.Rect();
                root.getWindowVisibleDisplayFrame(r);
                int screenH = root.getRootView().getHeight();
                int diff = screenH - r.bottom;
                if (diff > dp(100)) ime = diff;
            }
            safeTopPx = top;
            safeBottomPx = bot;
            imeBottomPx = ime;
            applySafeInsets();
            return insets;
        });

        ensureAppExportFolder();
        setContentView(root);
        applySideBarPositionAndBg();
        applyImmersiveMode();

        if (!skipHomeOnce && uiPrefs.getBoolean("splash_enabled", true)) {
            showTwoStageSplash(root);
        }

        boolean handledIntent = handleIncomingIntent(getIntent());
        if (!sessionInitialized) {
            sessionInitialized = true;
            if (!handledIntent) {
                checkAutosaveRecovery();
            }
        }
    }

    /**
     * v6.4.0: Single-stage 6-second Splash Screen on pure white (#FFFFFF) background.
     * Displays only the centered transparent BR app logo (no video).
     */
    private void showTwoStageSplash(final FrameLayout root) {
        final FrameLayout splash = new FrameLayout(this);
        splash.setBackgroundColor(Color.WHITE);
        splash.setClickable(true);
        splash.setFocusable(true);
        splash.setElevation(dp(40));

        final android.widget.ImageView logoIv = buildTransparentLogoView(172);
        FrameLayout.LayoutParams logoLp = new FrameLayout.LayoutParams(dp(172), dp(172));
        logoLp.gravity = Gravity.CENTER;
        logoIv.setAlpha(0f);
        logoIv.setScaleX(0.86f);
        logoIv.setScaleY(0.86f);
        splash.addView(logoIv, logoLp);
        logoIv.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(600)
                .withEndAction(() -> logoIv.animate().scaleX(1.06f).scaleY(1.06f).setDuration(5100).start())
                .start();

        root.addView(splash, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));

        final Runnable finishSplash = () -> {
            if (splash.getParent() == null) return;
            splash.animate().alpha(0f).setDuration(260).withEndAction(() -> {
                if (splash.getParent() instanceof ViewGroup) {
                    ((ViewGroup) splash.getParent()).removeView(splash);
                }
            }).start();
        };

        // Hold for exactly 6 seconds then enter the app directly
        animHandler.postDelayed(finishSplash, 6000);
    }

    private void applyChromeDir(View v) {
        v.setLayoutDirection(Strings.isArabic() ? View.LAYOUT_DIRECTION_RTL : View.LAYOUT_DIRECTION_LTR);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        handleIncomingIntent(intent);
    }

    private boolean handleIncomingIntent(Intent intent) {
        if (intent != null && Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null) {
            importFromUri(intent.getData(), false);
            return true;
        }
        return false;
    }

    @Override
    protected void onResume() {
        super.onResume();
        glView.onResume();
        applyImmersiveMode();
        glView.requestRender();
        syncState();
    }

    @Override
    protected void onPause() {
        curAnimPlaying = false;
        animHandler.removeCallbacks(animTickRunnable);
        if (hasUnsavedChanges && glView != null) {
            final File dir = getFilesDir();
            glView.queueEvent(() -> {
                final byte[] data = NativeBridge.saveProjectBrs();
                if (data != null && data.length >= 16) {
                    new Thread(() -> writeAutosaveAtomic(dir, data)).start();
                }
            });
        }
        glView.onPause();
        super.onPause();
    }

    private File autosaveFile() {
        return new File(getFilesDir(), "autosave.brs");
    }

    private void writeAutosaveAtomic(File dir, byte[] data) {
        File tmp = new File(dir, "autosave.brs.tmp");
        File dst = new File(dir, "autosave.brs");
        File bak1 = new File(dir, "autosave_1.brs");
        File bak2 = new File(dir, "autosave_2.brs");
        try (FileOutputStream fos = new FileOutputStream(tmp)) {
            fos.write(data);
            fos.flush();
        } catch (Exception ignored) {
            return;
        }
        if (tmp.exists()) {
            //noinspection ResultOfMethodCallIgnored
            if (bak1.exists()) bak1.renameTo(bak2);
            //noinspection ResultOfMethodCallIgnored
            if (dst.exists()) dst.renameTo(bak1);
            //noinspection ResultOfMethodCallIgnored
            tmp.renameTo(dst);
        }
    }

    private void deleteAutosave() {
        File f = autosaveFile();
        if (f.exists()) {
            //noinspection ResultOfMethodCallIgnored
            f.delete();
        }
    }

    private void checkAutosaveRecovery() {
        File f = autosaveFile();
        if (!f.exists() || f.length() < 16) {
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle(Strings.recoveryTitle())
                .setMessage(Strings.recoveryMsg())
                .setPositiveButton(Strings.restore(), (d, w) -> {
                    new Thread(() -> {
                        try (FileInputStream fis = new FileInputStream(f)) {
                            byte[] bytes = readAllBytes(fis);
                            glView.queueRenderAction(() -> {
                                final String res = NativeBridge.loadProjectBrs(bytes);
                                final String json = NativeBridge.getStateJson();
                                runOnUiThread(() -> {
                                    if (res != null && res.startsWith("ERR:")) {
                                        showErrorDialog(Strings.errTitle(), res.substring(4));
                                    } else {
                                        hasUnsavedChanges = false;
                                        toast(res);
                                    }
                                    lastOutlinerSignature = "";
                                    applyStateJson(json);
                                });
                            });
                        } catch (Exception e) {
                            runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
                        }
                    }).start();
                })
                .setNegativeButton(Strings.discard(), (d, w) -> deleteAutosave())
                .show();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (glView != null) {
            glView.queueEvent(() -> NativeBridge.onTrimMemory(level));
        }
    }

    @SuppressWarnings("deprecation")
    private void applyImmersiveMode() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) {
                c.hide(WindowInsets.Type.statusBars() | WindowInsets.Type.navigationBars());
                c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            );
        }
    }

    private void runAndSync(Runnable glAction) {
        hasUnsavedChanges = true;
        glView.queueRenderAction(() -> {
            glAction.run();
            final String json = NativeBridge.getStateJson();
            runOnUiThread(() -> applyStateJson(json));
        });
    }

    private void runResultAndSync(java.util.concurrent.Callable<String> glAction) {
        hasUnsavedChanges = true;
        glView.queueRenderAction(() -> {
            String res = null;
            try {
                res = glAction.call();
            } catch (Exception e) {
                res = "ERR:" + e.getMessage();
            }
            final String finalRes = res;
            final String json = NativeBridge.getStateJson();
            runOnUiThread(() -> {
                if (finalRes != null && finalRes.startsWith("ERR:")) {
                    showErrorDialog(Strings.errTitle(), finalRes.substring(4));
                }
                applyStateJson(json);
            });
        });
    }

    private void handlePieAction(int idx, float tx, float ty) {
        switch (idx) {
            case 0: // Cycle Shading
                runAndSync(() -> NativeBridge.setShadingMode((curShading + 1) % 4));
                break;
            case 1: // Add Cube
                runAndSync(() -> NativeBridge.addPrimitive(0));
                break;
            case 2: // Toggle World / Local
                runAndSync(() -> NativeBridge.setTransformSpace(curSpace == 0 ? 1 : 0));
                break;
            case 3: // Duplicate
                runResultAndSync(() -> NativeBridge.clipboardAction(2));
                break;
            case 4: // Frame
                glView.queueRenderAction(NativeBridge::frameAll);
                break;
            case 5: // 3D Cursor Here
                runAndSync(() -> NativeBridge.placeCursorAtScreen(tx, ty));
                break;
            case 6: // Toggle Snap
                runAndSync(() -> NativeBridge.setSnapSettings(!curSnapEnabled, curSnapMove, curSnapRot, curSnapScale));
                break;
            case 7: // Measure Tool
                runAndSync(() -> NativeBridge.setToolMode(5));
                break;
            default:
                break;
        }
    }

    private void styleBarContainer(View v, int bgMode, int radiusDp) {
        if (v == null) return;
        if (bgMode == 1) {
            // Glass: frosted translucent dark tint with subtle bright border
            v.setBackground(roundBox(0x5A1A1E26, dp(radiusDp), 0x66FFFFFF));
        } else if (bgMode == 2) {
            // None: floating buttons with no container box
            v.setBackground(null);
        } else {
            // Solid: classic dark panel
            v.setBackground(roundBox(COL_PANEL, dp(radiusDp), COL_PANEL_BORDER));
        }
    }

    private void rebuildTopBarInPlace() {
        if (rootLayout == null) return;
        int idx = topBarView != null ? rootLayout.indexOfChild(topBarView) : -1;
        if (topBarView != null) rootLayout.removeView(topBarView);
        topCompactOpenGroup = -1;
        topBarView = buildTopBar();
        applyChromeDir(topBarView);
        if (idx >= 0) rootLayout.addView(topBarView, idx);
        else rootLayout.addView(topBarView);
        applySafeInsets();
        syncState();
    }

    private void rebuildSideBarInPlace() {
        if (rootLayout == null) return;
        int idx = leftRailView != null ? rootLayout.indexOfChild(leftRailView) : -1;
        if (leftRailView != null) rootLayout.removeView(leftRailView);
        sideCompactOpenGroup = -1;
        leftRailView = buildLeftRail();
        if (idx >= 0) rootLayout.addView(leftRailView, idx);
        else rootLayout.addView(leftRailView);
        applySideBarPositionAndBg();
        applySafeInsets();
        syncState();
    }

    private void applySideBarPositionAndBg() {
        if (leftRailView != null && leftRailView.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) leftRailView.getLayoutParams();
            int horiz = (sideBarPos == 1) ? Gravity.END : Gravity.START;
            int vert = (sideBarLayout == 1) ? Gravity.BOTTOM : Gravity.CENTER_VERTICAL;
            lp.gravity = horiz | vert;
            lp.leftMargin = (sideBarPos == 1) ? 0 : dp(8);
            lp.rightMargin = (sideBarPos == 1) ? dp(8) : 0;
            leftRailView.setLayoutParams(lp);
            if (leftRailView instanceof ScrollView && ((ScrollView) leftRailView).getChildCount() > 0) {
                styleBarContainer(((ScrollView) leftRailView).getChildAt(0), sideBarBg, 10);
            }
        }
        if (rightDrawer != null && rightDrawer.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams dlp = (FrameLayout.LayoutParams) rightDrawer.getLayoutParams();
            dlp.gravity = (sideBarPos == 1) ? Gravity.START : Gravity.END;
            dlp.leftMargin = dp(8);
            dlp.rightMargin = dp(8);
            rightDrawer.setLayoutParams(dlp);
        }
    }

    private View buildTopBar() {
        if (topBarLayout == 1) {
            return buildTopBarCompact10();
        }
        return buildTopBarClassic();
    }

    private View buildTopBarClassic() {
        topCompactSubRow = null;
        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        styleBarContainer(scroll, topBarBg, 10);
        scroll.setPadding(dp(6), dp(5), dp(6), dp(5));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);

        android.widget.ImageView logoIv = buildTransparentLogoView(26);
        LinearLayout.LayoutParams logoLp = new LinearLayout.LayoutParams(dp(26), dp(26));
        logoLp.rightMargin = dp(6);
        logoLp.leftMargin = dp(2);
        row.addView(logoIv, logoLp);

        TextView brand = new TextView(this);
        brand.setText("BLENDER RS");
        brand.setTextColor(COL_ORANGE);
        brand.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        brand.setTypeface(Typeface.DEFAULT_BOLD);
        brand.setPadding(dp(2), dp(4), dp(8), dp(4));
        row.addView(brand);

        modeToggleBtn = chipButton(Strings.modeObj(), COL_BTN, COL_TEXT);
        modeToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        modeToggleBtn.setOnClickListener(v ->
                runResultAndSync(() -> NativeBridge.setInteractionMode((curMode + 1) % 5)));
        row.addView(modeToggleBtn);

        uvToggleBtn = chipButton(Strings.uvBtn(), COL_BTN, COL_CYAN);
        uvToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        uvToggleBtn.setOnClickListener(v -> {
            boolean show = uvOverlayPanel.getVisibility() != View.VISIBLE;
            uvOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
            highlightChip(uvToggleBtn, show);
            if (show) refreshUvEditor();
        });
        row.addView(uvToggleBtn);

        shdToggleBtn = chipButton(Strings.shdBtn(), COL_BTN, 0xFFF5A623);
        shdToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        shdToggleBtn.setOnClickListener(v -> {
            boolean show = shaderOverlayPanel.getVisibility() != View.VISIBLE;
            shaderOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
            highlightChip(shdToggleBtn, show);
            if (show) refreshShaderGraph();
        });
        row.addView(shdToggleBtn);

        graphToggleBtn = chipButton(Strings.graphBtn(), COL_BTN, 0xFF7CE8A8);
        graphToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        graphToggleBtn.setOnClickListener(v -> {
            boolean show = graphOverlayPanel.getVisibility() != View.VISIBLE;
            graphOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
            highlightChip(graphToggleBtn, show);
            if (show) refreshGraphEditor();
        });
        row.addView(graphToggleBtn);

        addDivider(row, true);

        String[] shadeNames = {
                Strings.shadeWire(), Strings.shadeSolid(), Strings.shadeMat(),
                Strings.shadeXRay(), Strings.shadeClay(), Strings.shadeChrome()
        };
        for (int i = 0; i < shadeNames.length; i++) {
            final int mode = i;
            TextView b = chipButton(shadeNames[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> runAndSync(() -> NativeBridge.setShadingMode(mode)));
            shadingBtns[i] = b;
            row.addView(b);
        }

        addDivider(row, true);

        String[] camLabels = {Strings.camFront(), Strings.camRight(), Strings.camTop(), Strings.camIso()};
        int[] camIds = {0, 1, 2, 5};
        for (int i = 0; i < camLabels.length; i++) {
            final int p = camIds[i];
            TextView b = chipButton(camLabels[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> glView.queueRenderAction(() -> NativeBridge.setCameraPreset(p)));
            row.addView(b);
        }

        orthoBtn = chipButton(Strings.persp(), COL_BTN, COL_TEXT);
        orthoBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleOrtho));
        row.addView(orthoBtn);

        upAxisBtn = chipButton("Y-Up", COL_BTN, COL_TEXT);
        upAxisBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setUpAxis(curUpAxis == 0 ? 1 : 0)));
        row.addView(upAxisBtn);

        gridBtn = chipButton(Strings.grid(), COL_BTN, COL_TEXT);
        gridBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleGrid));
        row.addView(gridBtn);

        TextView lightBtn = chipButton(Strings.light(), COL_BTN, COL_TEXT);
        lightBtn.setOnClickListener(v -> runAndSync(NativeBridge::cycleLight));
        row.addView(lightBtn);

        addDivider(row, true);

        snapBtn = chipButton(Strings.snap(), COL_BTN, COL_TEXT);
        snapBtn.setOnClickListener(v -> runAndSync(() ->
                NativeBridge.setSnapSettings(!curSnapEnabled, curSnapMove, curSnapRot, curSnapScale)));
        snapBtn.setOnLongClickListener(v -> {
            showSnapDialog();
            return true;
        });
        row.addView(snapBtn);

        spaceBtn = chipButton(Strings.worldSpace(), COL_BTN, COL_TEXT);
        spaceBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setTransformSpace(curSpace == 0 ? 1 : 0)));
        row.addView(spaceBtn);

        undoBtn = chipButton(Strings.undo(), COL_BTN, COL_TEXT);
        undoBtn.setOnClickListener(v -> runAndSync(NativeBridge::undo));
        row.addView(undoBtn);

        redoBtn = chipButton(Strings.redo(), COL_BTN, COL_TEXT);
        redoBtn.setOnClickListener(v -> runAndSync(NativeBridge::redo));
        row.addView(redoBtn);

        addDivider(row, true);

        TextView homeBtn = chipButton(Strings.t("Home", "الرئيسية"), 0xFF334A66, 0xFFFFFFFF);
        homeBtn.setTypeface(Typeface.DEFAULT_BOLD);
        homeBtn.setOnClickListener(v -> showHomeScreen(true));
        row.addView(homeBtn);

        TextView fileBtn = chipButton(Strings.t("File ▾", "ملف ▾"), 0xFF4D3B6E, 0xFFFFE7C2);
        fileBtn.setTypeface(Typeface.DEFAULT_BOLD);
        fileBtn.setOnClickListener(v -> showFileMenuDialog());
        row.addView(fileBtn);

        panelToggleBtn = chipButton(Strings.inspector(), COL_ORANGE, 0xFF1A1B1E);
        panelToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        panelToggleBtn.setOnClickListener(v -> toggleInspectorDrawer());
        row.addView(panelToggleBtn);

        scroll.addView(row);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.leftMargin = dp(6);
        lp.rightMargin = dp(6);
        lp.topMargin = dp(8);
        scroll.setLayoutParams(lp);
        return scroll;
    }

    private android.widget.ImageView buildTransparentLogoView(int sizeDp) {
        android.widget.ImageView iv = new android.widget.ImageView(this);
        iv.setScaleType(android.widget.ImageView.ScaleType.FIT_CENTER);
        iv.setBackground(null); // Always transparent / no background
        int customId = getResources().getIdentifier("app_logo", "drawable", getPackageName());
        iv.setImageResource(customId != 0 ? customId : R.drawable.ic_launcher_fg);
        return iv;
    }

    private void toggleInspectorDrawer() {
        boolean show = rightDrawer.getVisibility() != View.VISIBLE;
        rightDrawer.setVisibility(show ? View.VISIBLE : View.GONE);
        if (panelToggleBtn != null && topBarLayout != 1) {
            panelToggleBtn.setText(show ? Strings.close() : Strings.inspector());
        } else if (panelToggleBtn != null) {
            panelToggleBtn.setBackground(roundBox(show ? 0xFF2E7D32 : COL_ORANGE, dp(6), 0x44FFFFFF));
        }
        if (show) {
            lastOutlinerSignature = "";
            syncState();
        }
    }

    private TextView compactTopBtn(String label, int bg, int fg, float weight) {
        TextView b = chipButton(label, bg, fg);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 8.8f);
        b.setGravity(Gravity.CENTER);
        b.setSingleLine(true);
        b.setPadding(dp(2), dp(5), dp(2), dp(5));
        b.setMinHeight(dp(30));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                0, dp(30), weight);
        lp.leftMargin = dp(1);
        lp.rightMargin = dp(1);
        b.setLayoutParams(lp);
        return b;
    }

    private TextView compactTopIconBtn(int drawableRes, int bg) {
        TextView b = new TextView(this);
        b.setBackground(roundBox(bg, dp(6), 0x33FFFFFF));
        b.setGravity(Gravity.CENTER);
        b.setPadding(0, 0, 0, 0);
        android.graphics.drawable.Drawable d = getDrawable(drawableRes);
        if (d != null) {
            d = d.mutate();
            int s = dp(17);
            d.setBounds(0, 0, s, s);
            b.setCompoundDrawables(null, d, null, null);
        }
        b.setPadding(dp(1), dp(6), dp(1), dp(0));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                0, dp(30), 0.78f);
        lp.leftMargin = dp(1);
        lp.rightMargin = dp(1);
        b.setLayoutParams(lp);
        return b;
    }

    private void setTopGroupLabel(int gi, String label) {
        if (gi < 0 || gi > 2) return;
        topCompactGroupLabels[gi] = label;
        if (topCompactGroupBtns[gi] != null) {
            topCompactGroupBtns[gi].setText(label);
        }
    }

    private View buildTopBarCompact10() {
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        wrap.setGravity(Gravity.FILL_HORIZONTAL);

        LinearLayout barBox = new LinearLayout(this);
        barBox.setOrientation(LinearLayout.HORIZONTAL);
        barBox.setGravity(Gravity.CENTER_VERTICAL);
        styleBarContainer(barBox, topBarBg, 10);
        barBox.setPadding(dp(4), dp(3), dp(4), dp(3));

        // Larger, clearer transparent BR app logo anchored on the left
        barBox.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        android.widget.ImageView logoIv = buildTransparentLogoView(40);
        LinearLayout.LayoutParams logoLp = new LinearLayout.LayoutParams(dp(40), dp(40));
        logoLp.rightMargin = dp(5);
        barBox.addView(logoIv, logoLp);

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setLayoutDirection(Strings.isArabic() ? View.LAYOUT_DIRECTION_RTL : View.LAYOUT_DIRECTION_LTR);

        // 1. Inspector (crisp vector icon)
        boolean inspOpen = rightDrawer != null && rightDrawer.getVisibility() == View.VISIBLE;
        panelToggleBtn = compactTopIconBtn(R.drawable.ic_tb_inspector, inspOpen ? 0xFF2E7D32 : COL_ORANGE);
        panelToggleBtn.setOnClickListener(v -> toggleInspectorDrawer());
        row.addView(panelToggleBtn);

        // 2. File (crisp folder vector icon)
        TextView fileBtn = compactTopIconBtn(R.drawable.ic_tb_file, 0xFF4D3B6E);
        fileBtn.setOnClickListener(v -> showFileMenuDialog());
        row.addView(fileBtn);

        // 3. Home (crisp home vector icon)
        TextView homeBtn = compactTopIconBtn(R.drawable.ic_tb_home, 0xFF334A66);
        homeBtn.setOnClickListener(v -> showHomeScreen(true));
        row.addView(homeBtn);

        // 4. Undo (WORD instead of arrow icon)
        undoBtn = compactTopBtn(Strings.undo(), COL_BTN, COL_TEXT, 1.05f);
        undoBtn.setOnClickListener(v -> runAndSync(NativeBridge::undo));
        row.addView(undoBtn);

        // 5. Redo (WORD instead of arrow icon)
        redoBtn = compactTopBtn(Strings.redo(), COL_BTN, COL_TEXT, 1.05f);
        redoBtn.setOnClickListener(v -> runAndSync(NativeBridge::redo));
        row.addView(redoBtn);

        // 6. Snap (crisp magnet vector icon)
        snapBtn = compactTopIconBtn(R.drawable.ic_tb_snap, COL_BTN);
        snapBtn.setOnClickListener(v -> runAndSync(() ->
                NativeBridge.setSnapSettings(!curSnapEnabled, curSnapMove, curSnapRot, curSnapScale)));
        snapBtn.setOnLongClickListener(v -> { showSnapDialog(); return true; });
        row.addView(snapBtn);

        // 7. World/Local (crisp globe vector icon)
        spaceBtn = compactTopIconBtn(R.drawable.ic_tb_world, COL_BTN);
        spaceBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setTransformSpace(curSpace == 0 ? 1 : 0)));
        row.addView(spaceBtn);

        // 8, 9, 10: Three dropdown group buttons showing SELECTED option label; GREEN when open!
        for (int g = 0; g < 3; g++) {
            final int gi = g;
            TextView gb = compactTopBtn(topCompactGroupLabels[g], COL_BTN, COL_TEXT, 1.0f);
            gb.setTypeface(Typeface.DEFAULT_BOLD);
            gb.setOnClickListener(v -> toggleTopCompactGroup(gi));
            topCompactGroupBtns[g] = gb;
            row.addView(gb);
        }

        barBox.addView(row, new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        wrap.addView(barBox, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Sub-row shown directly below the 10 fixed buttons
        topCompactSubRow = new LinearLayout(this);
        topCompactSubRow.setOrientation(LinearLayout.HORIZONTAL);
        topCompactSubRow.setGravity(Gravity.CENTER_VERTICAL);
        topCompactSubRow.setVisibility(View.GONE);
        topCompactSubRow.setPadding(dp(4), dp(4), dp(4), dp(4));
        styleBarContainer(topCompactSubRow, topBarBg, 8);

        HorizontalScrollView subScroll = new HorizontalScrollView(this);
        subScroll.setHorizontalScrollBarEnabled(false);
        subScroll.addView(topCompactSubRow);
        LinearLayout.LayoutParams subLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        subLp.topMargin = dp(4);
        wrap.addView(subScroll, subLp);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.leftMargin = dp(6);
        lp.rightMargin = dp(6);
        lp.topMargin = dp(8);
        wrap.setLayoutParams(lp);
        return wrap;
    }

    private void toggleTopCompactGroup(int gi) {
        if (topCompactSubRow == null) return;
        if (topCompactOpenGroup == gi) {
            topCompactOpenGroup = -1;
            topCompactSubRow.setVisibility(View.GONE);
        } else {
            topCompactOpenGroup = gi;
            topCompactSubRow.removeAllViews();
            populateTopCompactSubRow(gi);
            topCompactSubRow.setVisibility(View.VISIBLE);
        }
        for (int i = 0; i < 3; i++) {
            if (topCompactGroupBtns[i] != null) {
                boolean active = (i == topCompactOpenGroup);
                topCompactGroupBtns[i].setBackground(roundBox(
                        active ? 0xFF2E7D32 : COL_BTN, dp(6),
                        active ? 0xFF81C784 : 0x33FFFFFF));
                topCompactGroupBtns[i].setTextColor(active ? Color.WHITE : COL_TEXT);
                topCompactGroupBtns[i].setText(topCompactGroupLabels[i]);
            }
        }
        applySafeInsets();
    }

    private void populateTopCompactSubRow(int gi) {
        if (gi == 0) {
            // Group 1: OBJ, UV, SHD, CRV (Graph)
            final String[] mShort = {"OBJ", "EDT", "SCL", "WGT", "POS"};
            modeToggleBtn = chipButton(Strings.modeObj(), COL_BTN, COL_TEXT);
            modeToggleBtn.setOnClickListener(v -> {
                int next = (curMode + 1) % 5;
                setTopGroupLabel(0, mShort[next]);
                runResultAndSync(() -> NativeBridge.setInteractionMode(next));
            });
            topCompactSubRow.addView(modeToggleBtn);

            uvToggleBtn = chipButton(Strings.uvBtn(), COL_BTN, COL_CYAN);
            uvToggleBtn.setOnClickListener(v -> {
                boolean show = uvOverlayPanel.getVisibility() != View.VISIBLE;
                uvOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
                highlightChip(uvToggleBtn, show);
                setTopGroupLabel(0, show ? "UV" : mShort[Math.max(0, Math.min(4, curMode))]);
                if (show) refreshUvEditor();
            });
            topCompactSubRow.addView(uvToggleBtn);

            shdToggleBtn = chipButton(Strings.shdBtn(), COL_BTN, 0xFFF5A623);
            shdToggleBtn.setOnClickListener(v -> {
                boolean show = shaderOverlayPanel.getVisibility() != View.VISIBLE;
                shaderOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
                highlightChip(shdToggleBtn, show);
                setTopGroupLabel(0, show ? "SHD" : mShort[Math.max(0, Math.min(4, curMode))]);
                if (show) refreshShaderGraph();
            });
            topCompactSubRow.addView(shdToggleBtn);

            graphToggleBtn = chipButton(Strings.graphBtn(), COL_BTN, 0xFF7CE8A8);
            graphToggleBtn.setOnClickListener(v -> {
                boolean show = graphOverlayPanel.getVisibility() != View.VISIBLE;
                graphOverlayPanel.setVisibility(show ? View.VISIBLE : View.GONE);
                highlightChip(graphToggleBtn, show);
                setTopGroupLabel(0, show ? "GRF" : mShort[Math.max(0, Math.min(4, curMode))]);
                if (show) refreshGraphEditor();
            });
            topCompactSubRow.addView(graphToggleBtn);
        } else if (gi == 1) {
            // Group 2: Shading modes
            String[] shadeNames = {
                    Strings.shadeWire(), Strings.shadeSolid(), Strings.shadeMat(),
                    Strings.shadeXRay(), Strings.shadeClay(), Strings.shadeChrome()
            };
            String[] shadeShort = {"Wire", "Solid", "Mat", "XRay", "Clay", "Chrm"};
            for (int i = 0; i < shadeNames.length; i++) {
                final int mode = i;
                TextView b = chipButton(shadeNames[i], COL_BTN, COL_TEXT);
                b.setOnClickListener(v -> {
                    setTopGroupLabel(1, shadeShort[mode]);
                    runAndSync(() -> NativeBridge.setShadingMode(mode));
                });
                shadingBtns[i] = b;
                topCompactSubRow.addView(b);
            }
        } else if (gi == 2) {
            // Group 3: Camera presets, Persp/Ortho, Y/Z-Up, Grid, Light
            String[] camLabels = {Strings.camFront(), Strings.camRight(), Strings.camTop(), Strings.camIso()};
            String[] camShort = {"Frnt", "Rght", "Top", "Iso"};
            int[] camIds = {0, 1, 2, 5};
            for (int i = 0; i < camLabels.length; i++) {
                final int p = camIds[i];
                final String lbl = camShort[i];
                TextView b = chipButton(camLabels[i], COL_BTN, COL_TEXT);
                b.setOnClickListener(v -> {
                    setTopGroupLabel(2, lbl);
                    glView.queueRenderAction(() -> NativeBridge.setCameraPreset(p));
                });
                topCompactSubRow.addView(b);
            }
            orthoBtn = chipButton(Strings.persp(), COL_BTN, COL_TEXT);
            orthoBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleOrtho));
            topCompactSubRow.addView(orthoBtn);

            upAxisBtn = chipButton("Y-Up", COL_BTN, COL_TEXT);
            upAxisBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setUpAxis(curUpAxis == 0 ? 1 : 0)));
            topCompactSubRow.addView(upAxisBtn);

            gridBtn = chipButton(Strings.grid(), COL_BTN, COL_TEXT);
            gridBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleGrid));
            topCompactSubRow.addView(gridBtn);

            topLightBtn = chipButton(Strings.light() + " " + (curLightCycle + 1), COL_BTN, COL_TEXT);
            topLightBtn.setOnClickListener(v -> {
                curLightCycle = (curLightCycle + 1) % 4;
                String lbl = Strings.light() + " " + (curLightCycle + 1);
                topLightBtn.setText(lbl);
                setTopGroupLabel(2, "Lgt" + (curLightCycle + 1));
                recordLog("ACT", "Light preset -> " + lbl);
                runAndSync(NativeBridge::cycleLight);
            });
            topCompactSubRow.addView(topLightBtn);

            final TextView vpStyleBtn = chipButton(
                    curViewportStyle == 1 ? "Roblox" : "Blender",
                    curViewportStyle == 1 ? 0xFF1E88E5 : 0xFF3A3F4B,
                    Color.WHITE);
            vpStyleBtn.setOnClickListener(v -> {
                curViewportStyle = (curViewportStyle == 0) ? 1 : 0;
                getSharedPreferences("bmrs_prefs", MODE_PRIVATE).edit()
                        .putInt("viewport_style", curViewportStyle).apply();
                String lbl = (curViewportStyle == 1) ? "Roblox" : "Blender";
                vpStyleBtn.setText(lbl);
                vpStyleBtn.setBackground(roundBox(
                        curViewportStyle == 1 ? 0xFF1E88E5 : 0xFF3A3F4B, dp(6), 0x44FFFFFF));
                setTopGroupLabel(2, curViewportStyle == 1 ? "Rblx" : "Blnd");
                runResultAndSync(() -> NativeBridge.setViewportStyle(curViewportStyle));
            });
            topCompactSubRow.addView(vpStyleBtn);
        }
        syncState();
    }

    private View buildLeftRail() {
        if (sideBarLayout == 1) {
            return buildSideBarCompact5();
        }
        return buildSideBarClassic();
    }

    private View buildSideBarClassic() {
        compactSelBtn = null;
        compactAxisBtn = null;
        compactSelList = null;
        compactAxisList = null;

        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);

        LinearLayout rail = new LinearLayout(this);
        rail.setOrientation(LinearLayout.VERTICAL);
        rail.setGravity(Gravity.CENTER_HORIZONTAL);
        styleBarContainer(rail, sideBarBg, 10);
        rail.setPadding(dp(4), dp(6), dp(4), dp(6));

        String[] tools = {"SEL", "G", "R", "S", "CUR", "MSR", "BOX", "LSO", "KNF"};
        for (int i = 0; i < tools.length; i++) {
            final int mode = i;
            TextView b = railButton(tools[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> {
                glView.setCurrentTool(mode);
                runAndSync(() -> NativeBridge.setToolMode(mode));
            });
            toolBtns[i] = b;
            rail.addView(b);
        }

        editRailGroup = new LinearLayout(this);
        editRailGroup.setOrientation(LinearLayout.VERTICAL);
        editRailGroup.setGravity(Gravity.CENTER_HORIZONTAL);
        editRailGroup.setVisibility(View.GONE);
        addDivider(editRailGroup, false);
        String[] elems = {"V", "E", "F"};
        for (int i = 0; i < 3; i++) {
            final int el = i;
            TextView eb = railButton(elems[i], COL_BTN, COL_ORANGE);
            eb.setTypeface(Typeface.DEFAULT_BOLD);
            eb.setOnClickListener(v -> runAndSync(() -> NativeBridge.setEditElement(el)));
            editElemBtns[i] = eb;
            editRailGroup.addView(eb);
        }
        propRailBtn = railButton("PRP", COL_BTN, COL_CYAN);
        propRailBtn.setOnClickListener(v ->
                runAndSync(() -> NativeBridge.setProportionalEdit(!curPropEnabled, curPropRadius, curPropFalloff)));
        editRailGroup.addView(propRailBtn);
        rail.addView(editRailGroup);

        addDivider(rail, false);

        String[] axes = {"ALL", "X", "Y", "Z"};
        int[] axisColors = {COL_TEXT, COL_RED, COL_GREEN, COL_BLUE};
        for (int i = 0; i < 4; i++) {
            final int a = i;
            TextView b = railButton(axes[i], COL_BTN, axisColors[i]);
            b.setOnClickListener(v -> runAndSync(() -> NativeBridge.setAxisConstraint(a)));
            axisBtns[i] = b;
            rail.addView(b);
        }

        addDivider(rail, false);

        multiBtn = railButton("MLT", COL_BTN, COL_TEXT);
        multiBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setMultiSelectMode(!curMultiSelect)));
        rail.addView(multiBtn);

        TextView fitBtn = railButton("FIT", 0xFF343A46, COL_TEXT);
        fitBtn.setOnClickListener(v -> glView.queueRenderAction(NativeBridge::frameAll));
        rail.addView(fitBtn);

        TextView addQuick = railButton("+", COL_ORANGE, 0xFF1A1B1E);
        addQuick.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        addQuick.setOnClickListener(v -> {
            rightDrawer.setVisibility(View.VISIBLE);
            if (panelToggleBtn != null && topBarLayout != 1) panelToggleBtn.setText(Strings.close());
            else if (panelToggleBtn != null) panelToggleBtn.setBackground(roundBox(0xFF2E7D32, dp(6), 0x44FFFFFF));
            lastOutlinerSignature = "";
            syncState();
        });
        rail.addView(addQuick);

        sv.addView(rail);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = ((sideBarPos == 1) ? Gravity.END : Gravity.START) | Gravity.CENTER_VERTICAL;
        lp.leftMargin = (sideBarPos == 1) ? 0 : dp(8);
        lp.rightMargin = (sideBarPos == 1) ? dp(8) : 0;
        lp.topMargin = dp(52);
        lp.bottomMargin = dp(38);
        sv.setLayoutParams(lp);
        return sv;
    }

    private View buildSideBarCompact5() {
        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);

        LinearLayout rail = new LinearLayout(this);
        rail.setOrientation(LinearLayout.VERTICAL);
        rail.setGravity(Gravity.CENTER_HORIZONTAL);
        styleBarContainer(rail, sideBarBg, 10);
        rail.setPadding(dp(4), dp(6), dp(4), dp(6));

        // 1. Expandable Tool (SEL / G / R / S / CUR / MSR / BOX / LSO / KNF)
        final String[] tools = {"SEL", "G", "R", "S", "CUR", "MSR", "BOX", "LSO", "KNF"};
        compactSelBtn = railButton(tools[Math.max(0, Math.min(8, curTool))] + " ▾", COL_ORANGE, 0xFF1A1B1E);
        compactSelBtn.setTypeface(Typeface.DEFAULT_BOLD);
        compactSelBtn.setOnClickListener(v -> toggleSideCompactGroup(0));
        rail.addView(compactSelBtn);

        compactSelList = new LinearLayout(this);
        compactSelList.setOrientation(LinearLayout.VERTICAL);
        compactSelList.setGravity(Gravity.CENTER_HORIZONTAL);
        compactSelList.setVisibility(View.GONE);
        for (int i = 0; i < tools.length; i++) {
            final int mode = i;
            TextView b = railButton(tools[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> {
                curTool = mode;
                glView.setCurrentTool(mode);
                runAndSync(() -> NativeBridge.setToolMode(mode));
                if (compactSelBtn != null) compactSelBtn.setText(tools[mode] + " ▾");
                toggleSideCompactGroup(-1);
            });
            toolBtns[i] = b;
            compactSelList.addView(b);
        }
        rail.addView(compactSelList);

        // 2. Expandable Axis (ALL / X / Y / Z)
        final String[] axes = {"ALL", "X", "Y", "Z"};
        final int[] axisColors = {COL_TEXT, COL_RED, COL_GREEN, COL_BLUE};
        compactAxisBtn = railButton(axes[Math.max(0, Math.min(3, curAxis))] + " ▾", COL_BTN, axisColors[Math.max(0, Math.min(3, curAxis))]);
        compactAxisBtn.setTypeface(Typeface.DEFAULT_BOLD);
        compactAxisBtn.setOnClickListener(v -> toggleSideCompactGroup(1));
        rail.addView(compactAxisBtn);

        compactAxisList = new LinearLayout(this);
        compactAxisList.setOrientation(LinearLayout.VERTICAL);
        compactAxisList.setGravity(Gravity.CENTER_HORIZONTAL);
        compactAxisList.setVisibility(View.GONE);
        for (int i = 0; i < 4; i++) {
            final int a = i;
            TextView b = railButton(axes[i], COL_BTN, axisColors[i]);
            b.setOnClickListener(v -> {
                curAxis = a;
                runAndSync(() -> NativeBridge.setAxisConstraint(a));
                if (compactAxisBtn != null) {
                    compactAxisBtn.setText(axes[a] + " ▾");
                    compactAxisBtn.setTextColor(axisColors[a]);
                }
                toggleSideCompactGroup(-1);
            });
            axisBtns[i] = b;
            compactAxisList.addView(b);
        }
        rail.addView(compactAxisList);

        // 3. MLT
        multiBtn = railButton("MLT", COL_BTN, COL_TEXT);
        multiBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.setMultiSelectMode(!curMultiSelect)));
        rail.addView(multiBtn);

        // 4. FIT
        TextView fitBtn = railButton("FIT", 0xFF343A46, COL_TEXT);
        fitBtn.setOnClickListener(v -> glView.queueRenderAction(NativeBridge::frameAll));
        rail.addView(fitBtn);

        // 5. +
        TextView addQuick = railButton("+", COL_ORANGE, 0xFF1A1B1E);
        addQuick.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        addQuick.setOnClickListener(v -> {
            rightDrawer.setVisibility(View.VISIBLE);
            if (panelToggleBtn != null && topBarLayout != 1) panelToggleBtn.setText(Strings.close());
            else if (panelToggleBtn != null) panelToggleBtn.setBackground(roundBox(0xFF2E7D32, dp(6), 0x44FFFFFF));
            lastOutlinerSignature = "";
            syncState();
        });
        rail.addView(addQuick);

        sv.addView(rail);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = ((sideBarPos == 1) ? Gravity.END : Gravity.START) | Gravity.BOTTOM;
        lp.leftMargin = (sideBarPos == 1) ? 0 : dp(8);
        lp.rightMargin = (sideBarPos == 1) ? dp(8) : 0;
        lp.topMargin = dp(52);
        lp.bottomMargin = dp(84);
        sv.setLayoutParams(lp);
        return sv;
    }

    private void toggleSideCompactGroup(int gi) {
        if (sideCompactOpenGroup == gi) sideCompactOpenGroup = -1;
        else sideCompactOpenGroup = gi;
        if (compactSelList != null) {
            compactSelList.setVisibility(sideCompactOpenGroup == 0 ? View.VISIBLE : View.GONE);
        }
        if (compactAxisList != null) {
            compactAxisList.setVisibility(sideCompactOpenGroup == 1 ? View.VISIBLE : View.GONE);
        }
    }

    private TextView buildHudPill() {
        TextView tv = new TextView(this);
        tv.setTextColor(COL_CYAN);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setPadding(dp(12), dp(5), dp(12), dp(5));
        tv.setBackground(roundBox(0xE01A1E24, dp(16), 0x882CE3F5));
        tv.setVisibility(View.GONE);
        tv.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.measureAction(0)));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
        lp.topMargin = dp(52);
        tv.setLayoutParams(lp);
        return tv;
    }

    private LinearLayout buildRightDrawer() {
        LinearLayout container = new LinearLayout(this);
        container.setOrientation(LinearLayout.VERTICAL);
        container.setBackground(roundBox(COL_PANEL, dp(12), COL_PANEL_BORDER));
        container.setPadding(dp(8), dp(8), dp(8), dp(8));

        // v3.4.0: Pinned Workspaces tab strip to cut scrolling by ~70%
        android.widget.HorizontalScrollView wsScroll = new android.widget.HorizontalScrollView(this);
        wsScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout wsRow = new LinearLayout(this);
        wsRow.setOrientation(LinearLayout.HORIZONTAL);
        wsRow.setPadding(0, 0, 0, dp(6));
        String[] wsNames = {
                Strings.t("All", "الكل"),
                Strings.t("Layout", "تخطيط"),
                Strings.t("Model", "نمذجة"),
                Strings.t("Sculpt", "نحت"),
                Strings.t("UV/Paint", "UV/رسم"),
                Strings.t("Shading", "خامات"),
                Strings.t("Rig/Anim", "حركة"),
                Strings.t("Render", "تصيير")
        };
        for (int i = 0; i < wsNames.length; i++) {
            final int wi = i;
            TextView wb = chipButton(wsNames[i], i == 0 ? COL_ORANGE : COL_BTN, Color.WHITE);
            wb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            wb.setPadding(dp(8), dp(4), dp(8), dp(4));
            LinearLayout.LayoutParams wlp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            wlp.rightMargin = dp(4);
            wb.setLayoutParams(wlp);
            wb.setOnClickListener(v -> {
                activeWorkspace = wi;
                applyWorkspaceFilter();
            });
            workspaceBtns[i] = wb;
            wsRow.addView(wb);
        }
        wsScroll.addView(wsRow);
        container.addView(wsScroll);

        // v6.1.0: Pinned Smart Live Search (no Enter needed; jumps + white circular pulse!)
        EditText searchBox = new EditText(this);
        searchBox.setHint(Strings.t("Search tools, buttons, objects...", "ابحث عن أداة أو زر أو عنصر..."));
        searchBox.setHintTextColor(COL_MUTED);
        searchBox.setTextColor(COL_TEXT);
        searchBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f);
        searchBox.setSingleLine(true);
        searchBox.setPadding(dp(8), dp(5), dp(8), dp(5));
        searchBox.setBackground(roundBox(0xFF1A1C20, dp(6), 0x44FFFFFF));
        LinearLayout.LayoutParams sblp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        sblp.bottomMargin = dp(5);
        searchBox.setLayoutParams(sblp);
        searchBox.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {
                searchQuery = s == null ? "" : s.toString().trim().toLowerCase(Locale.ROOT);
                lastOutlinerSignature = "";
                if (lastStateObj != null) {
                    rebuildOutliner(lastStateObj);
                }
                scheduleSmartInspectorJump(searchQuery);
            }
            @Override public void afterTextChanged(Editable s) {}
        });
        container.addView(searchBox);

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        inspectorScroll = scroll;
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        inspectorContent = content;

        wsLayoutGroup = new LinearLayout(this);
        wsLayoutGroup.setOrientation(LinearLayout.VERTICAL);
        content.addView(wsLayoutGroup);

        // --- OUTLINER ---
        LinearLayout outHeader = new LinearLayout(this);
        outHeader.setOrientation(LinearLayout.HORIZONTAL);
        outHeader.setGravity(Gravity.CENTER_VERTICAL);
        outHeader.addView(sectionHeader(Strings.secOutliner()), rowLp(1f));
        TextView addColBtn = chipButton(Strings.addCollection(), 0xFF34445B, 0xFFE5F0FF);
        addColBtn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        addColBtn.setPadding(dp(7), dp(4), dp(7), dp(4));
        addColBtn.setOnClickListener(v -> showAddCollectionDialog());
        outHeader.addView(addColBtn);
        wsLayoutGroup.addView(outHeader);

        // Filter row (All / Vis / Sel)
        LinearLayout filterRow = new LinearLayout(this);
        filterRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] fNames = {Strings.filterAll(), Strings.filterVis(), Strings.filterSel()};
        for (int i = 0; i < 3; i++) {
            final int fi = i;
            TextView fb = miniButton(fNames[i], COL_BTN, COL_TEXT);
            fb.setOnClickListener(v -> {
                outlinerFilter = fi;
                updateFilterHighlights();
                lastOutlinerSignature = "";
                if (lastStateObj != null) rebuildOutliner(lastStateObj);
            });
            filterBtns[i] = fb;
            filterRow.addView(fb, rowLp(1f));
        }
        updateFilterHighlights();
        wsLayoutGroup.addView(filterRow);

        // Selection batch row (Select All / None / Invert)
        LinearLayout selRow = new LinearLayout(this);
        selRow.setOrientation(LinearLayout.HORIZONTAL);
        TextView sAll = miniButton(Strings.selAll(), 0xFF2B3039, COL_TEXT);
        sAll.setOnClickListener(v -> runAndSync(() -> NativeBridge.selectAllAction(0)));
        TextView sNone = miniButton(Strings.selNone(), 0xFF2B3039, COL_TEXT);
        sNone.setOnClickListener(v -> runAndSync(() -> NativeBridge.selectAllAction(1)));
        TextView sInv = miniButton(Strings.selInv(), 0xFF2B3039, COL_TEXT);
        sInv.setOnClickListener(v -> runAndSync(() -> NativeBridge.selectAllAction(2)));
        selRow.addView(sAll, rowLp(1f));
        selRow.addView(sNone, rowLp(1f));
        selRow.addView(sInv, rowLp(1f));
        LinearLayout.LayoutParams srlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        srlp.topMargin = dp(2);
        srlp.bottomMargin = dp(4);
        wsLayoutGroup.addView(selRow, srlp);

        outlinerList = new LinearLayout(this);
        outlinerList.setOrientation(LinearLayout.VERTICAL);
        wsLayoutGroup.addView(outlinerList);

        // --- TRANSFORM & HIERARCHY ---
        wsLayoutGroup.addView(sectionHeader(Strings.secTransform()));
        transformReadout = new TextView(this);
        transformReadout.setTextColor(COL_MUTED);
        transformReadout.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        transformReadout.setTypeface(Typeface.MONOSPACE);
        transformReadout.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        transformReadout.setPadding(dp(6), dp(5), dp(6), dp(5));
        transformReadout.setBackground(roundBox(0xFF1A1C20, dp(6), 0x33FFFFFF));
        transformReadout.setOnClickListener(v -> showTransformDialog());
        wsLayoutGroup.addView(transformReadout);

        String[] trLabels = {
                Strings.editXyz(), Strings.applyXform(),
                Strings.parentToActive(), Strings.clearParent()
        };
        wsLayoutGroup.addView(buttonGrid(trLabels, 2, idx -> {
            switch (idx) {
                case 0: showTransformDialog(); break;
                case 1: runResultAndSync(() -> NativeBridge.applyTransforms(false, true, true)); break;
                case 2: runResultAndSync(NativeBridge::parentSelectedToActive); break;
                case 3: runResultAndSync(NativeBridge::clearParentSelected); break;
                default: break;
            }
        }, 0xFF2B323D));

        TextView snapCfgBtn = fullWidthButton(Strings.snapSetup(), 0xFF2F3542, COL_TEXT);
        snapCfgBtn.setOnClickListener(v -> showSnapDialog());
        wsLayoutGroup.addView(snapCfgBtn);

        // --- CURSOR · CLIPBOARD · MEASURE ---
        wsLayoutGroup.addView(sectionHeader(Strings.secCursorClip()));
        String[] ccLabels = {
                Strings.copy(), Strings.paste(),
                Strings.dup(), Strings.instDup(),
                Strings.unlinkMesh(), Strings.origGeom(),
                Strings.origCur(), Strings.origFloor(),
                Strings.selToCur(), Strings.curToSel(),
                Strings.curToZero(), Strings.measureSel()
        };
        wsLayoutGroup.addView(buttonGrid(ccLabels, 2, idx -> {
            switch (idx) {
                case 0: runResultAndSync(() -> NativeBridge.clipboardAction(0)); break;
                case 1: runResultAndSync(() -> NativeBridge.clipboardAction(1)); break;
                case 2: runResultAndSync(() -> NativeBridge.clipboardAction(2)); break;
                case 3: runResultAndSync(() -> NativeBridge.clipboardAction(3)); break;
                case 4: runResultAndSync(() -> NativeBridge.clipboardAction(4)); break;
                case 5: runResultAndSync(() -> NativeBridge.cursorAction(3)); break;
                case 6: runResultAndSync(() -> NativeBridge.cursorAction(4)); break;
                case 7: runResultAndSync(() -> NativeBridge.cursorAction(5)); break;
                case 8: runResultAndSync(() -> NativeBridge.cursorAction(2)); break;
                case 9: runResultAndSync(() -> NativeBridge.cursorAction(1)); break;
                case 10: runResultAndSync(() -> NativeBridge.cursorAction(0)); break;
                case 11: runResultAndSync(() -> NativeBridge.measureAction(1)); break;
                default: break;
            }
        }, 0xFF2B2F38));

        TextView clrMsr = fullWidthButton(Strings.clearMsr(), 0xFF2B3538, COL_CYAN);
        clrMsr.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.measureAction(0)));
        wsLayoutGroup.addView(clrMsr);

        // --- ADD PRIMITIVES ---
        wsLayoutGroup.addView(sectionHeader(Strings.secAdd()));
        wsLayoutGroup.addView(buttonGrid(Strings.primNames(), 2, idx -> runAndSync(() -> NativeBridge.addPrimitive(idx)), COL_BTN));

        // --- EDIT / MESH OPS ---
        wsLayoutGroup.addView(sectionHeader(Strings.secEdit()));
        int[] editActions = {0, 1, 2, 9, 7, 3, 10, 11, 4, 8};
        wsLayoutGroup.addView(buttonGrid(Strings.editNames(), 2, idx -> {
            final int act = editActions[idx];
            runResultAndSync(() -> NativeBridge.editAction(act));
        }, 0xFF2D323A));

        TextView delBtn = fullWidthButton(Strings.deleteSelected(), 0xFF6B2A2A, 0xFFFFD8D8);
        delBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.editAction(6)));
        wsLayoutGroup.addView(delBtn);

        // --- EDIT MODE (BMESH) ---
        editModeSection = new LinearLayout(this);
        editModeSection.setOrientation(LinearLayout.VERTICAL);
        editModeSection.setVisibility(View.GONE);
        editModeSection.addView(sectionHeader(Strings.secEditMode()));

        editStatsBadge = new TextView(this);
        editStatsBadge.setTextColor(COL_ORANGE);
        editStatsBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        editStatsBadge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        editStatsBadge.setPadding(dp(6), dp(3), dp(6), dp(5));
        editModeSection.addView(editStatsBadge);

        editModeSection.addView(buttonGrid(Strings.bmeshSelectNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.bmeshSelectAction(idx)), 0xFF2B323D));

        final float[] opP1 = {0.45f, 0.45f, 0.22f, 0.14f, 0.0f, 0.0f, 0.02f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 15.0f, 0.0f};
        final int[] opP2 = {0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        final int[] opIds = {0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 7, 11, 12, 13};
        editModeSection.addView(buttonGrid(Strings.bmeshOpNames(), 2, idx -> {
            final int id = opIds[idx];
            final float p1 = opP1[idx];
            final int p2 = opP2[idx];
            runResultAndSync(() -> NativeBridge.bmeshOp(id, p1, p2));
        }, 0xFF342E28));

        LinearLayout v66EditRow = new LinearLayout(this);
        TextView bridgeLoopsBtn = chipButton(Strings.t("Bridge Loops (v6.6)", "جسر الحلقات (v6.6)"), 0xFF2B4652, COL_CYAN);
        bridgeLoopsBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.bmeshOp(10, 0f, 0)));
        TextView gridFillBtn = chipButton(Strings.t("Grid Fill (v6.6)", "ملء شبكي (v6.6)"), 0xFF3E3454, Color.WHITE);
        gridFillBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.bmeshOp(13, 0f, 0)));
        v66EditRow.addView(bridgeLoopsBtn, rowLp(1f));
        v66EditRow.addView(gridFillBtn, rowLp(1f));
        editModeSection.addView(v66EditRow);

        propCheckBox = new CheckBox(this);
        propCheckBox.setText(Strings.propEdit());
        propCheckBox.setTextColor(COL_CYAN);
        propCheckBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        propCheckBox.setOnClickListener(v ->
                runAndSync(() -> NativeBridge.setProportionalEdit(propCheckBox.isChecked(), curPropRadius, curPropFalloff)));
        editModeSection.addView(propCheckBox);

        propRadiusBar = new SeekBar(this);
        propRadiusBar.setMax(50); // 0.2 .. 5.2
        propRadiusBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curPropRadius = 0.2f + (p / 10f);
                    glView.queueRenderAction(() ->
                            NativeBridge.setProportionalEdit(curPropEnabled, curPropRadius, curPropFalloff));
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        editModeSection.addView(propRadiusBar);

        LinearLayout falloffRow = new LinearLayout(this);
        falloffRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] falloffNames = Strings.falloffNames();
        for (int i = 0; i < 4; i++) {
            final int fid = i;
            TextView fb = chipButton(falloffNames[i], COL_BTN, COL_TEXT);
            fb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            fb.setOnClickListener(v ->
                    runAndSync(() -> NativeBridge.setProportionalEdit(curPropEnabled, curPropRadius, fid)));
            falloffBtns[i] = fb;
            falloffRow.addView(fb, rowLp(1f));
        }
        editModeSection.addView(falloffRow);
        content.addView(editModeSection);

        // --- BOOLEANS · CURVES · 3D TEXT · PROCEDURAL ---
        advancedSection = new LinearLayout(this);
        advancedSection.setOrientation(LinearLayout.VERTICAL);
        advancedSection.addView(sectionHeader(Strings.secAdvanced()));

        advancedSection.addView(buttonGrid(Strings.boolNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.booleanOp(idx)), 0xFF3E2E4A));

        advancedSection.addView(buttonGrid(Strings.curveNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.addCurve(idx, 0.14f, 24)), 0xFF283D47));

        activeCurveSection = new LinearLayout(this);
        activeCurveSection.setOrientation(LinearLayout.VERTICAL);
        activeCurveSection.setVisibility(View.GONE);
        activeCurveSection.setPadding(dp(4), dp(4), dp(4), dp(4));
        activeCurveSection.setBackground(roundBox(0xFF1F2B33, dp(6), 0x442CE3F5));
        activeCurveSection.addView(smallLabel(Strings.secCurveActive()));

        curveBevelBar = new SeekBar(this);
        curveBevelBar.setMax(50); // 0.02 .. 0.52
        curveBevelBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curCurveBevel = 0.02f + (p / 100f);
                    glView.queueRenderAction(() ->
                            NativeBridge.updateActiveCurve(curCurveBevel, curCurveRes, curCurveClosed));
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        activeCurveSection.addView(curveBevelBar);

        curveResBar = new SeekBar(this);
        curveResBar.setMax(60); // 6 .. 66
        curveResBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curCurveRes = 6 + p;
                    glView.queueRenderAction(() ->
                            NativeBridge.updateActiveCurve(curCurveBevel, curCurveRes, curCurveClosed));
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        activeCurveSection.addView(curveResBar);

        curveClosedBox = new CheckBox(this);
        curveClosedBox.setText(Strings.curveClosed());
        curveClosedBox.setTextColor(COL_TEXT);
        curveClosedBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        curveClosedBox.setOnClickListener(v -> {
            curCurveClosed = curveClosedBox.isChecked();
            runResultAndSync(() -> NativeBridge.updateActiveCurve(curCurveBevel, curCurveRes, curCurveClosed));
        });
        activeCurveSection.addView(curveClosedBox);

        TextView cvtBtn = fullWidthButton(Strings.curveToMesh(), 0xFF2D4B5A, 0xFFFFFFFF);
        cvtBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::convertCurveToMesh));
        activeCurveSection.addView(cvtBtn);
        advancedSection.addView(activeCurveSection);

        LinearLayout tsRow = new LinearLayout(this);
        tsRow.setOrientation(LinearLayout.HORIZONTAL);
        TextView txt3d = chipButton(Strings.text3dBtn(), 0xFF5A421F, 0xFFFFE5B8);
        txt3d.setOnClickListener(v -> showText3dDialog());
        TextView lathe = chipButton(Strings.spinLatheBtn(), 0xFF473A2B, 0xFFFFE5C8);
        lathe.setOnClickListener(v -> showSpinLatheDialog());
        tsRow.addView(txt3d, rowLp(1f));
        tsRow.addView(lathe, rowLp(1f));
        advancedSection.addView(tsRow);

        advancedSection.addView(buttonGrid(Strings.procNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.addProcedural(idx)), 0xFF2E3830));
        content.addView(advancedSection);

        // --- MODIFIER STACK (v0.6) ---
        modifierSection = new LinearLayout(this);
        modifierSection.setOrientation(LinearLayout.VERTICAL);
        modifierSection.addView(sectionHeader(Strings.secModifiers()));

        modifiersList = new LinearLayout(this);
        modifiersList.setOrientation(LinearLayout.VERTICAL);
        modifierSection.addView(modifiersList);

        modifierSection.addView(buttonGrid(Strings.modNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.addModifier(idx)), 0xFF2B3442));

        LinearLayout v42ModRow = new LinearLayout(this);
        TextView waveBtn = chipButton(Strings.t("Wave (v4.2)", "موجة (v4.2)"), 0xFF2E3F54, COL_CYAN);
        waveBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.addModifier(11)));
        TextView sphBtn = chipButton(Strings.t("Spherify (v4.2)", "تكوير (v4.2)"), 0xFF3E3454, Color.WHITE);
        sphBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.addModifier(12)));
        v42ModRow.addView(waveBtn, rowLp(1f));
        v42ModRow.addView(sphBtn, rowLp(1f));
        modifierSection.addView(v42ModRow);

        TextView applyAllBtn = fullWidthButton(Strings.applyAllMods(), 0xFF2C503B, 0xFFD9FFE6);
        applyAllBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.modifierAction(0, 6)));
        modifierSection.addView(applyAllBtn);
        content.addView(modifierSection);

        // --- SCULPT MODE (v0.7) ---
        sculptSection = new LinearLayout(this);
        sculptSection.setOrientation(LinearLayout.VERTICAL);
        sculptSection.setVisibility(View.GONE);
        sculptSection.addView(sectionHeader(Strings.secSculpt()));

        sculptStatsBadge = new TextView(this);
        sculptStatsBadge.setTextColor(COL_CYAN);
        sculptStatsBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        sculptStatsBadge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        sculptStatsBadge.setPadding(dp(6), dp(2), dp(6), dp(4));
        sculptSection.addView(sculptStatsBadge);

        String[] bNames = Strings.brushNames();
        for (int row = 0; row < 4; row++) {
            LinearLayout br = new LinearLayout(this);
            br.setOrientation(LinearLayout.HORIZONTAL);
            for (int col = 0; col < 3; col++) {
                final int bid = row * 3 + col;
                TextView bb = chipButton(bNames[bid], COL_BTN, COL_TEXT);
                bb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
                bb.setOnClickListener(v -> runAndSync(() -> NativeBridge.setSculptBrush(bid)));
                brushBtns[bid] = bb;
                br.addView(bb, rowLp(1f));
            }
            sculptSection.addView(br);
        }

        sculptSection.addView(smallLabel(Strings.brushRadius()));
        sculptRadiusBar = new SeekBar(this);
        sculptRadiusBar.setMax(39); // 0.1 .. 4.0
        sculptRadiusBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curSculptRadius = 0.1f + (p / 10f);
                    pushSculptSettings();
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        sculptSection.addView(sculptRadiusBar);

        sculptSection.addView(smallLabel(Strings.brushStrength()));
        sculptStrengthBar = new SeekBar(this);
        sculptStrengthBar.setMax(100);
        sculptStrengthBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curSculptStrength = Math.max(0.02f, p / 100f);
                    pushSculptSettings();
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        sculptSection.addView(sculptStrengthBar);

        LinearLayout symRow = new LinearLayout(this);
        symRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] sLabels = {"Sym X", "Sym Y", "Sym Z", "Rad"};
        for (int i = 0; i < 4; i++) {
            final int si = i;
            TextView sb = chipButton(sLabels[i], COL_BTN, COL_TEXT);
            sb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            sb.setOnClickListener(v -> {
                if (si == 0) curSymX = !curSymX;
                else if (si == 1) curSymY = !curSymY;
                else if (si == 2) curSymZ = !curSymZ;
                else curRadialSym = curRadialSym >= 8 ? 1 : (curRadialSym == 1 ? 4 : curRadialSym + 2);
                pushSculptSettings();
                syncState();
            });
            symBtns[i] = sb;
            symRow.addView(sb, rowLp(1f));
        }
        sculptSection.addView(symRow);

        sculptInvertBox = new CheckBox(this);
        sculptInvertBox.setText(Strings.sculptInvert());
        sculptInvertBox.setTextColor(COL_RED);
        sculptInvertBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        sculptInvertBox.setOnClickListener(v -> { curSculptInvert = sculptInvertBox.isChecked(); pushSculptSettings(); syncState(); });
        sculptSection.addView(sculptInvertBox);

        sculptDyntopoBox = new CheckBox(this);
        sculptDyntopoBox.setText(Strings.sculptDyntopo());
        sculptDyntopoBox.setTextColor(COL_ORANGE);
        sculptDyntopoBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        sculptDyntopoBox.setOnClickListener(v -> { curDyntopo = sculptDyntopoBox.isChecked(); pushSculptSettings(); syncState(); });
        sculptSection.addView(sculptDyntopoBox);

        sculptPressureBox = new CheckBox(this);
        sculptPressureBox.setText(Strings.sculptPressure());
        sculptPressureBox.setTextColor(COL_TEXT);
        sculptPressureBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        sculptPressureBox.setOnClickListener(v -> { curUsePressure = sculptPressureBox.isChecked(); pushSculptSettings(); syncState(); });
        sculptSection.addView(sculptPressureBox);

        sculptPalmBox = new CheckBox(this);
        sculptPalmBox.setText(Strings.sculptPalm());
        sculptPalmBox.setTextColor(COL_TEXT);
        sculptPalmBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        sculptPalmBox.setOnClickListener(v -> {
            curPalmReject = sculptPalmBox.isChecked();
            glView.setPalmReject(curPalmReject);
            pushSculptSettings();
            syncState();
        });
        sculptSection.addView(sculptPalmBox);

        sculptSection.addView(buttonGrid(Strings.maskActions(), 2, idx ->
                runResultAndSync(() -> NativeBridge.sculptMaskAction(idx)), 0xFF33313A));

        TextView remeshBtn = fullWidthButton(Strings.voxelRemesh(), 0xFF284252, COL_CYAN);
        remeshBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.sculptVoxelRemesh(curRemeshRes)));
        sculptSection.addView(remeshBtn);

        LinearLayout v46Row = new LinearLayout(this);
        TextView mrBtn = chipButton(Strings.t("Multires +1", "تفاصيل +1"), 0xFF2D4C52, COL_CYAN);
        mrBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::sculptMultiresSubdivide));
        TextView retopoBtn = chipButton(Strings.t("Retopo Snap", "التصاق إعادة الشبكة"), 0xFF3E3454, Color.WHITE);
        retopoBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::sculptRetopoSnap));
        v46Row.addView(mrBtn, rowLp(1f));
        v46Row.addView(retopoBtn, rowLp(1f));
        sculptSection.addView(v46Row);

        content.addView(sculptSection);

        // --- UV UNWRAP & CHANNELS (v0.8) ---
        uvSection = new LinearLayout(this);
        uvSection.setOrientation(LinearLayout.VERTICAL);
        uvSection.addView(sectionHeader(Strings.secUv()));

        uvStatsBadge = new TextView(this);
        uvStatsBadge.setTextColor(COL_CYAN);
        uvStatsBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.2f);
        uvStatsBadge.setTypeface(Typeface.MONOSPACE);
        uvStatsBadge.setPadding(dp(6), dp(2), dp(6), dp(4));
        uvSection.addView(uvStatsBadge);

        uvSection.addView(buttonGrid(Strings.uvMethods(), 3, idx -> {
            runResultAndSync(() -> NativeBridge.uvUnwrap(idx));
            if (uvOverlayPanel != null && uvOverlayPanel.getVisibility() == View.VISIBLE) {
                refreshUvEditor();
            }
        }, 0xFF283A47));

        String[] uvOps = {
                Strings.uvPack(), Strings.markSeam(), Strings.clearSeam(),
                Strings.addUvMap(), Strings.nextUvMap()
        };
        uvSection.addView(buttonGrid(uvOps, 3, idx -> {
            switch (idx) {
                case 0: runResultAndSync(() -> NativeBridge.uvPack(0.025f)); break;
                case 1: runResultAndSync(() -> NativeBridge.seamAction(0)); break;
                case 2: runResultAndSync(() -> NativeBridge.seamAction(1)); break;
                case 3: runResultAndSync(() -> NativeBridge.uvChannelAction(0)); break;
                case 4: runResultAndSync(() -> NativeBridge.uvChannelAction(1)); break;
                default: break;
            }
            if (uvOverlayPanel != null && uvOverlayPanel.getVisibility() == View.VISIBLE) {
                refreshUvEditor();
            }
        }, 0xFF2C3440));

        uvCheckerBox = new CheckBox(this);
        uvCheckerBox.setText(Strings.uvChecker());
        uvCheckerBox.setTextColor(COL_ORANGE);
        uvCheckerBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        uvCheckerBox.setOnClickListener(v -> {
            curUvChecker = uvCheckerBox.isChecked();
            if (uvEditorView != null) uvEditorView.setShowChecker(curUvChecker);
            runAndSync(() -> NativeBridge.setUvChecker(curUvChecker));
        });
        uvSection.addView(uvCheckerBox);
        content.addView(uvSection);

        // --- PAINT & BAKE (v0.9) ---
        paintSection = new LinearLayout(this);
        paintSection.setOrientation(LinearLayout.VERTICAL);
        paintSection.setVisibility(View.GONE);
        paintSection.addView(sectionHeader(Strings.secPaint()));

        LinearLayout ptRow = new LinearLayout(this);
        ptRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] ptNames = Strings.paintTools();
        for (int i = 0; i < ptNames.length; i++) {
            final int tid = i;
            TextView tb = chipButton(ptNames[i], COL_BTN, COL_TEXT);
            tb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9f);
            tb.setOnClickListener(v -> { curPaintTool = tid; pushPaintSettings(); syncState(); });
            paintToolBtns[i] = tb;
            ptRow.addView(tb, rowLp(1f));
        }
        paintSection.addView(ptRow);

        LinearLayout blRow = new LinearLayout(this);
        blRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] blNames = Strings.blendModes();
        for (int i = 0; i < blNames.length; i++) {
            final int bid = i;
            TextView bb = chipButton(blNames[i], COL_BTN, COL_TEXT);
            bb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            bb.setOnClickListener(v -> { curPaintBlend = bid; pushPaintSettings(); syncState(); });
            paintBlendBtns[i] = bb;
            blRow.addView(bb, rowLp(1f));
        }
        paintSection.addView(blRow);

        LinearLayout alRow = new LinearLayout(this);
        alRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] alNames = Strings.alphaModes();
        for (int i = 0; i < alNames.length; i++) {
            final int aid = i;
            TextView ab = chipButton(alNames[i], COL_BTN, COL_TEXT);
            ab.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            ab.setOnClickListener(v -> { curPaintAlpha = aid; pushPaintSettings(); syncState(); });
            paintAlphaBtns[i] = ab;
            alRow.addView(ab, rowLp(1f));
        }
        paintSection.addView(alRow);

        // Paint Color Palette Swatches (10 rich swatches)
        float[][] paintPal = {
                {0.95f, 0.42f, 0.14f}, {0.92f, 0.22f, 0.25f}, {0.96f, 0.80f, 0.22f}, {0.26f, 0.82f, 0.42f}, {0.20f, 0.62f, 0.96f},
                {0.62f, 0.34f, 0.94f}, {0.92f, 0.92f, 0.95f}, {0.48f, 0.36f, 0.26f}, {0.28f, 0.30f, 0.35f}, {0.08f, 0.08f, 0.10f},
        };
        LinearLayout pal1 = new LinearLayout(this);
        LinearLayout pal2 = new LinearLayout(this);
        for (int i = 0; i < paintPal.length; i++) {
            final float[] pc = paintPal[i];
            View sw = new View(this);
            int rgb = Color.rgb((int) (pc[0] * 255), (int) (pc[1] * 255), (int) (pc[2] * 255));
            sw.setBackground(roundBox(rgb, dp(5), 0x55FFFFFF));
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(0, dp(22), 1f);
            slp.setMargins(dp(2), dp(2), dp(2), dp(2));
            sw.setLayoutParams(slp);
            sw.setOnClickListener(v -> {
                curPaintColor = new float[]{pc[0], pc[1], pc[2]};
                pushPaintSettings();
                syncState();
            });
            if (i < 5) pal1.addView(sw); else pal2.addView(sw);
        }
        paintSection.addView(pal1);
        paintSection.addView(pal2);

        paintSection.addView(smallLabel(Strings.brushRadius()));
        paintRadiusBar = new SeekBar(this);
        paintRadiusBar.setMax(29); // 0.1 .. 3.0
        paintRadiusBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curPaintRadius = 0.1f + p / 10f;
                    pushPaintSettings();
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        paintSection.addView(paintRadiusBar);

        paintSection.addView(smallLabel(Strings.brushStrength()));
        paintStrengthBar = new SeekBar(this);
        paintStrengthBar.setMax(100);
        paintStrengthBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {}
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curPaintStrength = Math.max(0.02f, p / 100f);
                    pushPaintSettings();
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) { syncState(); }
        });
        paintSection.addView(paintStrengthBar);

        LinearLayout psymRow = new LinearLayout(this);
        psymRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] psLabels = {"Sym X", "Sym Y", "Sym Z"};
        for (int i = 0; i < 3; i++) {
            final int si = i;
            TextView sb = chipButton(psLabels[i], COL_BTN, COL_TEXT);
            sb.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
            sb.setOnClickListener(v -> {
                if (si == 0) curPaintSymX = !curPaintSymX;
                else if (si == 1) curPaintSymY = !curPaintSymY;
                else curPaintSymZ = !curPaintSymZ;
                pushPaintSettings();
                syncState();
            });
            paintSymBtns[i] = sb;
            psymRow.addView(sb, rowLp(1f));
        }
        paintSection.addView(psymRow);

        paintPressureBox = new CheckBox(this);
        paintPressureBox.setText(Strings.sculptPressure());
        paintPressureBox.setTextColor(COL_TEXT);
        paintPressureBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        paintPressureBox.setOnClickListener(v -> {
            curPaintPressure = paintPressureBox.isChecked();
            pushPaintSettings();
            syncState();
        });
        paintSection.addView(paintPressureBox);

        TextView fillBtn = fullWidthButton(Strings.paintTools()[4], 0xFF5A3D22, 0xFFFFE5B8);
        fillBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::paintFillAll));
        paintSection.addView(fillBtn);

        paintSection.addView(smallLabel(Strings.t("Paint Layers (v6.8)", "طبقات الرسم (v6.8)")));
        String[] plNames = {
                Strings.t("Multiply", "ضرب"),
                Strings.t("Add", "إضاءة"),
                Strings.t("Overlay", "تراكب"),
                Strings.t("Grain", "حبيبات")
        };
        paintSection.addView(buttonGrid(plNames, 4, idx ->
                runResultAndSync(() -> NativeBridge.paintLayerOp(idx)), 0xFF343F52));

        paintSection.addView(smallLabel(Strings.t("Texture Ops (v4.3)", "أدوات النسيج (v4.3)")));
        LinearLayout texOpsRow = new LinearLayout(this);
        TextView tMir = chipButton(Strings.t("Mirror X", "تناظر X"), 0xFF2B4252, COL_CYAN);
        tMir.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.paintTextureFilter(0)));
        TextView tBlur = chipButton(Strings.t("Blur", "تنعيم"), 0xFF33404C, Color.WHITE);
        tBlur.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.paintTextureFilter(1)));
        TextView tInv = chipButton(Strings.t("Invert", "عكس ألوان"), 0xFF44334C, Color.WHITE);
        tInv.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.paintTextureFilter(2)));
        texOpsRow.addView(tMir, rowLp(1f));
        texOpsRow.addView(tBlur, rowLp(1f));
        texOpsRow.addView(tInv, rowLp(1f));
        paintSection.addView(texOpsRow);

        paintSection.addView(buttonGrid(Strings.bakeModes(), 3, idx ->
                runResultAndSync(() -> NativeBridge.bakeTexture(idx, 128)), 0xFF3E2E4A));

        TextView bakeZipBtn = fullWidthButton(
                Strings.t("Bake PBR Maps ZIP (256px · v5.2)", "خَبز خرائط PBR مضغوطة ZIP (v5.2)"),
                0xFF2D4652, COL_CYAN);
        bakeZipBtn.setOnClickListener(v -> {
            toast(Strings.t("Baking PBR Maps ZIP...", "جارٍ خَبز خرائط PBR..."));
            glView.queueEvent(() -> {
                final byte[] zip = NativeBridge.exportBakedPbrMapsZip(256);
                runOnUiThread(() -> showSaveOrShareDialog("baked_pbr_maps.zip", "application/zip", zip));
            });
        });
        paintSection.addView(bakeZipBtn);

        content.addView(paintSection);

        // --- PHASE 9 (v1.0): PBR, PROCEDURAL, SLOTS & TEXTURES ---
        pbrSection = new LinearLayout(this);
        pbrSection.setOrientation(LinearLayout.VERTICAL);
        pbrSection.addView(sectionHeader(Strings.secPbr()));

        matSlotBadge = new TextView(this);
        matSlotBadge.setTextColor(0xFFF5C16C);
        matSlotBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.2f);
        matSlotBadge.setTypeface(Typeface.MONOSPACE);
        matSlotBadge.setPadding(dp(6), dp(2), dp(6), dp(4));
        pbrSection.addView(matSlotBadge);

        pbrSection.addView(buttonGrid(Strings.matPresets(), 4, idx -> {
            runResultAndSync(() -> NativeBridge.applyMaterialPreset(idx));
            refreshShaderGraph();
        }, 0xFF303846));

        String[] slotOps = {"+ Slot", "Next", "Del", "Assign"};
        pbrSection.addView(buttonGrid(slotOps, 4, idx -> {
            runResultAndSync(() -> NativeBridge.materialSlotAction(idx, ""));
            refreshShaderGraph();
        }, 0xFF3B352B));

        String[] pNames = Strings.pbrProcNames();
        LinearLayout procRow1 = new LinearLayout(this);
        LinearLayout procRow2 = new LinearLayout(this);
        for (int i = 0; i < pNames.length; i++) {
            final int pk = i;
            TextView pb = miniChip(pNames[i], COL_BTN, COL_TEXT);
            pb.setOnClickListener(v -> { curPbrProc = pk; pushPbrSettings(); syncState(); });
            procBtns[i] = pb;
            (i < 4 ? procRow1 : procRow2).addView(pb, rowLp(1f));
        }
        pbrSection.addView(procRow1);
        pbrSection.addView(procRow2);

        String[] aNames = Strings.pbrAlphaModes();
        LinearLayout alphaRow = new LinearLayout(this);
        for (int i = 0; i < aNames.length; i++) {
            final int am = i;
            TextView ab = miniChip(aNames[i], COL_BTN, COL_TEXT);
            ab.setOnClickListener(v -> { curPbrAlphaMode = am; pushPbrSettings(); syncState(); });
            alphaModeBtns[i] = ab;
            alphaRow.addView(ab, rowLp(1f));
        }
        pbrSection.addView(alphaRow);

        pbrSection.addView(smallLabel(Strings.emissionStr()));
        pbrEmBar = new SeekBar(this);
        pbrEmBar.setMax(50);
        pbrEmBar.setProgress(0);
        pbrEmBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curPbrEmStr = p / 10f;
                pushPbrSettings();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        pbrSection.addView(pbrEmBar);

        pbrSection.addView(smallLabel(Strings.alphaLabel()));
        pbrAlphaBar = new SeekBar(this);
        pbrAlphaBar.setMax(100);
        pbrAlphaBar.setProgress(100);
        pbrAlphaBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curPbrAlpha = Math.max(0.05f, p / 100f);
                pushPbrSettings();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        pbrSection.addView(pbrAlphaBar);

        pbrSection.addView(smallLabel(Strings.normStrLabel()));
        pbrNormBar = new SeekBar(this);
        pbrNormBar.setMax(20);
        pbrNormBar.setProgress(0);
        pbrNormBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curPbrNormStr = p / 10f;
                pushPbrSettings();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        pbrSection.addView(pbrNormBar);

        LinearLayout texPickRow = new LinearLayout(this);
        TextView baseTexBtn = chipButton(Strings.importBaseTex(), 0xFF2B4B6B, Color.WHITE);
        baseTexBtn.setOnClickListener(v -> launchImagePicker(REQ_IMPORT_TEX));
        TextView normTexBtn = chipButton(Strings.importNormTex(), 0xFF4A3B6B, Color.WHITE);
        normTexBtn.setOnClickListener(v -> launchImagePicker(REQ_IMPORT_NORM));
        texPickRow.addView(baseTexBtn, rowLp(1f));
        texPickRow.addView(normTexBtn, rowLp(1f));
        pbrSection.addView(texPickRow);

        // v6.1.0: Direct shortcut to Shader Graph (GLSL ES 3.0), UV & Graph Editor inside Shading tab
        LinearLayout editorShortRow = new LinearLayout(this);
        editorShortRow.setOrientation(LinearLayout.HORIZONTAL);
        TextView openShdBtn = chipButton(Strings.t("Shader Graph (GLSL)", "عقد الشيدر (GLSL)"), 0xFF4A3520, 0xFFF5A623);
        openShdBtn.setOnClickListener(v -> {
            if (shaderOverlayPanel != null) {
                shaderOverlayPanel.setVisibility(View.VISIBLE);
                if (shdToggleBtn != null) highlightChip(shdToggleBtn, true);
                refreshShaderGraph();
            }
        });
        TextView openUvBtn = chipButton(Strings.t("UV", "UV"), 0xFF1E3E4A, COL_CYAN);
        openUvBtn.setOnClickListener(v -> {
            if (uvOverlayPanel != null) {
                uvOverlayPanel.setVisibility(View.VISIBLE);
                if (uvToggleBtn != null) highlightChip(uvToggleBtn, true);
                refreshUvEditor();
            }
        });
        TextView openGraphBtn = chipButton(Strings.t("Graph", "منحنيات"), 0xFF203E32, 0xFF7CE8A8);
        openGraphBtn.setOnClickListener(v -> {
            if (graphOverlayPanel != null) {
                graphOverlayPanel.setVisibility(View.VISIBLE);
                if (graphToggleBtn != null) highlightChip(graphToggleBtn, true);
                refreshGraphEditor();
            }
        });
        editorShortRow.addView(openShdBtn, rowLp(1.8f));
        editorShortRow.addView(openUvBtn, rowLp(0.8f));
        editorShortRow.addView(openGraphBtn, rowLp(0.9f));
        pbrSection.addView(editorShortRow);
        content.addView(pbrSection);

        // --- PHASE 10 (v1.1): LIGHTS, SKY/HDRI IBL & POST-PROCESSING ---
        lightsEnvSection = new LinearLayout(this);
        lightsEnvSection.setOrientation(LinearLayout.VERTICAL);
        lightsEnvSection.addView(sectionHeader(Strings.secLightsEnv()));

        lightsEnvSection.addView(buttonGrid(Strings.lightKinds(), 4, idx ->
                runResultAndSync(() -> NativeBridge.addLight(idx)), 0xFF4A4224));

        activeLightSection = new LinearLayout(this);
        activeLightSection.setOrientation(LinearLayout.VERTICAL);
        activeLightSection.setVisibility(View.GONE);
        activeLightSection.addView(smallLabel("Light Intensity"));
        lightIntBar = new SeekBar(this);
        lightIntBar.setMax(40);
        lightIntBar.setProgress(8);
        lightIntBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curLightIntensity = p * 0.5f;
                glView.queueRenderAction(() -> NativeBridge.updateActiveLight(
                        curLightColor[0], curLightColor[1], curLightColor[2],
                        curLightIntensity, curLightRange, curSpotDeg, curAreaSize, curLightShadows));
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        activeLightSection.addView(lightIntBar);
        lightsEnvSection.addView(activeLightSection);

        envStatsBadge = new TextView(this);
        envStatsBadge.setTextColor(COL_CYAN);
        envStatsBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f);
        envStatsBadge.setTypeface(Typeface.MONOSPACE);
        envStatsBadge.setPadding(dp(6), dp(2), dp(6), dp(2));
        lightsEnvSection.addView(envStatsBadge);

        String[] eModes = Strings.envModes();
        LinearLayout envRow = new LinearLayout(this);
        for (int i = 0; i < eModes.length; i++) {
            final int em = i;
            TextView eb = miniChip(eModes[i], COL_BTN, COL_TEXT);
            eb.setOnClickListener(v -> { curEnvMode = em; pushEnvSettings(); syncState(); });
            envModeBtns[i] = eb;
            envRow.addView(eb, rowLp(1f));
        }
        lightsEnvSection.addView(envRow);

        TextView hdrBtn = fullWidthButton(Strings.importHdr(), 0xFF28485C, 0xFFD9F3FF);
        hdrBtn.setOnClickListener(v -> launchHdrPicker());
        lightsEnvSection.addView(hdrBtn);

        lightsEnvSection.addView(smallLabel(Strings.sunElevLabel()));
        sunElevBar = new SeekBar(this);
        sunElevBar.setMax(90);
        sunElevBar.setProgress(34);
        sunElevBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curSunElev = p;
                pushEnvSettings();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        lightsEnvSection.addView(sunElevBar);

        lightsEnvSection.addView(smallLabel(Strings.sunAzimLabel()));
        sunAzimBar = new SeekBar(this);
        sunAzimBar.setMax(360);
        sunAzimBar.setProgress(42);
        sunAzimBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curSunAzim = p;
                pushEnvSettings();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        lightsEnvSection.addView(sunAzimBar);

        String[] sRes = {"512", "1024", "2048"};
        LinearLayout sResRow = new LinearLayout(this);
        for (int i = 0; i < 3; i++) {
            final int res = (i == 0) ? 512 : (i == 1 ? 1024 : 2048);
            TextView rb = miniChip("SH " + sRes[i], COL_BTN, COL_TEXT);
            rb.setOnClickListener(v -> { curShadowRes = res; pushPostProcess(); syncState(); });
            shadowResBtns[i] = rb;
            sResRow.addView(rb, rowLp(1f));
        }
        lightsEnvSection.addView(sResRow);

        shadowOnBox = new CheckBox(this);
        shadowOnBox.setText("Soft Shadows (PCF)");
        shadowOnBox.setTextColor(COL_TEXT);
        shadowOnBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.2f);
        shadowOnBox.setOnClickListener(v -> { curShadowOn = shadowOnBox.isChecked(); pushPostProcess(); syncState(); });
        lightsEnvSection.addView(shadowOnBox);

        catcherBox = new CheckBox(this);
        catcherBox.setText(Strings.shadowCatcher());
        catcherBox.setTextColor(COL_TEXT);
        catcherBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.2f);
        catcherBox.setOnClickListener(v -> { curCatcher = catcherBox.isChecked(); pushPostProcess(); syncState(); });
        lightsEnvSection.addView(catcherBox);

        String[] tModes = Strings.toneModes();
        LinearLayout toneRow = new LinearLayout(this);
        for (int i = 0; i < tModes.length; i++) {
            final int tm = i;
            TextView tb = miniChip(tModes[i], COL_BTN, COL_TEXT);
            tb.setOnClickListener(v -> { curToneMap = tm; pushPostProcess(); syncState(); });
            toneModeBtns[i] = tb;
            toneRow.addView(tb, rowLp(1f));
        }
        lightsEnvSection.addView(toneRow);

        lightsEnvSection.addView(smallLabel(Strings.exposureLabel()));
        expBar = new SeekBar(this);
        expBar.setMax(30);
        expBar.setProgress(10);
        expBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar s, int p, boolean u) {
                if (!u || updatingSliders) return;
                curPpExp = Math.max(0.2f, p / 10f);
                pushPostProcess();
            }
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
        });
        lightsEnvSection.addView(expBar);

        LinearLayout fxRow = new LinearLayout(this);
        bloomBox = new CheckBox(this);
        bloomBox.setText("Bloom");
        bloomBox.setTextColor(COL_TEXT);
        bloomBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.8f);
        bloomBox.setOnClickListener(v -> { curBloomOn = bloomBox.isChecked(); pushPostProcess(); syncState(); });
        ssaoBox = new CheckBox(this);
        ssaoBox.setText("SSAO");
        ssaoBox.setTextColor(COL_TEXT);
        ssaoBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.8f);
        ssaoBox.setOnClickListener(v -> { curSsaoOn = ssaoBox.isChecked(); pushPostProcess(); syncState(); });
        fxaaBox = new CheckBox(this);
        fxaaBox.setText("FXAA");
        fxaaBox.setTextColor(COL_TEXT);
        fxaaBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.8f);
        fxaaBox.setOnClickListener(v -> { curFxaaOn = fxaaBox.isChecked(); pushPostProcess(); syncState(); });
        fxRow.addView(bloomBox, rowLp(1f));
        fxRow.addView(ssaoBox, rowLp(1f));
        fxRow.addView(fxaaBox, rowLp(1f));
        lightsEnvSection.addView(fxRow);

        lightsEnvSection.addView(smallLabel(Strings.t("Lighting Rigs (v4.1)", "قوالب الإضاءة (v4.1)")));
        String[] rigNames = {
                Strings.t("Studio", "استوديو"),
                Strings.t("Sun", "شمس"),
                Strings.t("Rim", "درامي"),
                Strings.t("Sunset", "غروب")
        };
        lightsEnvSection.addView(buttonGrid(rigNames, 4, idx -> {
            final int preset = idx;
            runResultAndSync(() -> NativeBridge.applyLightingRig(preset));
        }, 0xFF3E3524));

        content.addView(lightsEnvSection);

        // --- PHASE 11 (v1.2): ASSET I/O & 3D PRINT INSPECTION ---
        LinearLayout assetIoSection = new LinearLayout(this);
        assetIoSection.setOrientation(LinearLayout.VERTICAL);
        assetIoSection.addView(sectionHeader(Strings.secAssetIo()));
        LinearLayout ioRow1 = new LinearLayout(this);
        TextView ioExpBtn = chipButton(Strings.exportDialogBtn(), 0xFF2D5944, Color.WHITE);
        ioExpBtn.setOnClickListener(v -> showExportDialog());
        TextView ioFldBtn = chipButton(Strings.importFolderBtn(), 0xFF2F486E, Color.WHITE);
        ioFldBtn.setOnClickListener(v -> launchFolderImport());
        ioRow1.addView(ioExpBtn, rowLp(1f));
        ioRow1.addView(ioFldBtn, rowLp(1f));
        assetIoSection.addView(ioRow1);

        LinearLayout ioRow2 = new LinearLayout(this);
        TextView ioPrintBtn = chipButton(Strings.printCheckBtn(), 0xFF5A3D22, 0xFFFFE5B8);
        ioPrintBtn.setOnClickListener(v -> showPrintCheckDialog());
        TextView ioShareBtn = chipButton(Strings.shareBtn() + " GLB", 0xFF423A68, Color.WHITE);
        ioShareBtn.setOnClickListener(v -> exportAndShareOrSave(0, false, true, 1.0f, false, true));
        ioRow2.addView(ioPrintBtn, rowLp(1f));
        ioRow2.addView(ioShareBtn, rowLp(1f));
        assetIoSection.addView(ioRow2);
        wsAssetIo = assetIoSection;
        content.addView(assetIoSection);

        // --- PHASE 12 (v1.3): RIGGING & SKINNING ---
        LinearLayout rigSection = new LinearLayout(this);
        rigSection.setOrientation(LinearLayout.VERTICAL);
        rigSection.addView(sectionHeader(Strings.secRig()));
        rigInfoLabel = smallLabel("No Armature selected");
        rigSection.addView(rigInfoLabel);

        LinearLayout rigRow1 = new LinearLayout(this);
        TextView addArmBtn = chipButton(Strings.addArmature(), 0xFF285566, Color.WHITE);
        addArmBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::addArmatureObject));
        TextView addBoneBtn = chipButton(Strings.addBone(), COL_BTN, COL_CYAN);
        addBoneBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::armatureAddBone));
        TextView delBoneBtn = chipButton(Strings.delBone(), 0xFF5A2A2A, Color.WHITE);
        delBoneBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::armatureDeleteBone));
        rigRow1.addView(addArmBtn, rowLp(1.2f));
        rigRow1.addView(addBoneBtn, rowLp(1f));
        rigRow1.addView(delBoneBtn, rowLp(0.9f));
        rigSection.addView(rigRow1);

        LinearLayout rigRow2 = new LinearLayout(this);
        TextView prevBoneBtn = chipButton("< Bone", COL_BTN, COL_TEXT);
        prevBoneBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.armatureSelectBone(Math.max(0, curActiveBone - 1))));
        TextView nextBoneBtn = chipButton("Bone >", COL_BTN, COL_TEXT);
        nextBoneBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.armatureSelectBone(Math.min(Math.max(0, curBoneCount - 1), curActiveBone + 1))));
        rigXrayBtn = chipButton(Strings.xrayBones(), COL_BTN, COL_CYAN);
        rigXrayBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.armatureSetXray(!curArmXray)));
        rigRow2.addView(prevBoneBtn, rowLp(1f));
        rigRow2.addView(nextBoneBtn, rowLp(1f));
        rigSection.addView(rigRow2);
        LinearLayout.LayoutParams xrLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        xrLp.setMargins(dp(2), dp(3), dp(2), dp(3));
        rigXrayBtn.setGravity(Gravity.CENTER);
        rigXrayBtn.setLayoutParams(xrLp);
        rigSection.addView(rigXrayBtn);

        LinearLayout rigRow3 = new LinearLayout(this);
        TextView autoWBtn = chipButton(Strings.autoWeights(), 0xFF3E4E24, 0xFFE6FFBC);
        autoWBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::parentAutoWeights));
        rigWpBtn = chipButton(Strings.weightPaint(), COL_BTN, 0xFFFFB84D);
        rigWpBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.weightPaintEnable(!curWpOn)));
        rigWpSubBtn = chipButton(Strings.wpSub(), COL_BTN, COL_TEXT);
        rigWpSubBtn.setOnClickListener(v -> {
            curWpSub = !curWpSub;
            highlightChip(rigWpSubBtn, curWpSub);
            glView.queueEvent(() -> NativeBridge.setWeightBrush(curWpRad, curWpStr, curWpSub));
        });
        rigRow3.addView(autoWBtn, rowLp(1.2f));
        rigRow3.addView(rigWpBtn, rowLp(1.2f));
        rigRow3.addView(rigWpSubBtn, rowLp(0.8f));
        rigSection.addView(rigRow3);

        LinearLayout rigRow4 = new LinearLayout(this);
        TextView normWBtn = chipButton(Strings.normWeights(), COL_BTN, COL_TEXT);
        normWBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::weightNormalize));
        TextView ikBtn = chipButton(Strings.solveIk(), 0xFF423A68, Color.WHITE);
        ikBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.solveIkToCursor(2)));
        TextView restBtn = chipButton(Strings.restPose(), COL_BTN, COL_TEXT);
        restBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::armatureResetPose));
        rigRow4.addView(normWBtn, rowLp(1f));
        rigRow4.addView(ikBtn, rowLp(1.2f));
        rigRow4.addView(restBtn, rowLp(1f));
        rigSection.addView(rigRow4);

        rigSection.addView(smallLabel("Bone Pose Rot (X / Y / Z)"));
        SeekBar.OnSeekBarChangeListener boneRotL = new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser || updatingSliders) return;
                curBoneRx = boneRotXBar.getProgress() - 180f;
                curBoneRy = boneRotYBar.getProgress() - 180f;
                curBoneRz = boneRotZBar.getProgress() - 180f;
                final float rx = curBoneRx, ry = curBoneRy, rz = curBoneRz;
                glView.queueRenderAction(() -> NativeBridge.armatureSetPose(0f, 0f, 0f, rx, ry, rz, 1f, 1f, 1f));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) { syncState(); }
        };
        boneRotXBar = new SeekBar(this); boneRotXBar.setMax(360); boneRotXBar.setProgress(180); boneRotXBar.setOnSeekBarChangeListener(boneRotL);
        boneRotYBar = new SeekBar(this); boneRotYBar.setMax(360); boneRotYBar.setProgress(180); boneRotYBar.setOnSeekBarChangeListener(boneRotL);
        boneRotZBar = new SeekBar(this); boneRotZBar.setMax(360); boneRotZBar.setProgress(180); boneRotZBar.setOnSeekBarChangeListener(boneRotL);
        rigSection.addView(boneRotXBar);
        rigSection.addView(boneRotYBar);
        rigSection.addView(boneRotZBar);

        TextView humRigBtn = fullWidthButton(
                Strings.t("Auto-Rig Humanoid (15 Bones · v4.7)", "هيكل بشري تلقائي (15 عظمة · v4.7)"),
                0xFF285546, 0xFF9EFFCC);
        humRigBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::addHumanoidArmature));
        rigSection.addView(humRigBtn);

        TextView savePoseBtn = fullWidthButton(Strings.savePose(), 0xFF2D4C5A, Color.WHITE);
        savePoseBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.poseSave("")));
        rigSection.addView(savePoseBtn);

        TextView mirrorWBtn = fullWidthButton(
                Strings.t("Mirror Weights X (-X -> +X)", "تناظر الأوزان X (-X -> +X)"),
                0xFF2D4652, COL_CYAN);
        mirrorWBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::weightMirrorX));
        rigSection.addView(mirrorWBtn);

        rigSection.addView(smallLabel(Strings.t("Bone Constraints (v3.9)", "قيود العظام (v3.9)")));
        String[] cNames = {
                Strings.t("CopyLoc", "نسخ موقع"),
                Strings.t("CopyRot", "نسخ دوران"),
                Strings.t("TrackTo", "تتبع"),
                Strings.t("Limit", "تقييد"),
                Strings.t("Floor", "أرضية"),
                Strings.t("Clear", "مسح")
        };
        rigSection.addView(buttonGrid(cNames, 3, idx -> {
            if (idx == 5) {
                runResultAndSync(NativeBridge::clearBoneConstraints);
            } else {
                final int kind = idx;
                runResultAndSync(() -> NativeBridge.addBoneConstraint(kind, 0.85f));
            }
        }, 0xFF333948));

        poseListBox = new LinearLayout(this);
        poseListBox.setOrientation(LinearLayout.VERTICAL);
        rigSection.addView(poseListBox);
        wsRig = rigSection;
        content.addView(rigSection);

        // --- PHASE 13 (v1.4): CAMERA & ANIMATION ---
        LinearLayout animCamSection = new LinearLayout(this);
        animCamSection.setOrientation(LinearLayout.VERTICAL);
        animCamSection.addView(sectionHeader(Strings.secAnimCam()));

        LinearLayout camRow1 = new LinearLayout(this);
        TextView addCamBtn = chipButton(Strings.addCamera(), 0xFF334A66, Color.WHITE);
        addCamBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::addCameraObject));
        camViewBtn = chipButton(Strings.camView(), COL_BTN, COL_CYAN);
        camViewBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.setCameraView(!curCamView)));
        TextView nextCamBtn = chipButton(Strings.nextCam(), COL_BTN, COL_TEXT);
        nextCamBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::cycleCamera));
        camRow1.addView(addCamBtn, rowLp(1f));
        camRow1.addView(camViewBtn, rowLp(1.1f));
        camRow1.addView(nextCamBtn, rowLp(1f));
        animCamSection.addView(camRow1);

        camSafeBtn = chipButton(Strings.safeFrames(), COL_BTN, COL_TEXT);
        camSafeBtn.setOnClickListener(v -> {
            curSafeFrames = !curSafeFrames;
            highlightChip(camSafeBtn, curSafeFrames);
            glView.queueRenderAction(() -> NativeBridge.setSafeFrames(curSafeFrames));
        });
        LinearLayout.LayoutParams sfLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        sfLp.setMargins(dp(2), dp(3), dp(2), dp(3));
        camSafeBtn.setGravity(Gravity.CENTER);
        camSafeBtn.setLayoutParams(sfLp);
        animCamSection.addView(camSafeBtn);

        animCamSection.addView(smallLabel("Focal Length (mm)"));
        camFocalBar = new SeekBar(this);
        camFocalBar.setMax(180);
        camFocalBar.setProgress(35);
        camFocalBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser || updatingSliders) return;
                curCamFocal = 15f + p;
                final float f = curCamFocal;
                glView.queueRenderAction(() -> NativeBridge.updateActiveCamera(f, curCamDof, curCamFocus, curCamFstop));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) { syncState(); }
        });
        animCamSection.addView(camFocalBar);

        LinearLayout keyRow = new LinearLayout(this);
        TextView kLrs = chipButton(Strings.keyLocRot(), 0xFF5A4218, 0xFFFFE599);
        kLrs.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.insertKeyframe(3));
            refreshGraphEditor();
        });
        TextView kBone = chipButton(Strings.keyBone(), 0xFF2B525A, COL_CYAN);
        kBone.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.insertKeyframe(6));
            refreshGraphEditor();
        });
        TextView kDel = chipButton(Strings.delKey(), 0xFF5A2A2A, Color.WHITE);
        kDel.setOnClickListener(v -> {
            runResultAndSync(NativeBridge::deleteKeyframe);
            refreshGraphEditor();
        });
        keyRow.addView(kLrs, rowLp(1f));
        keyRow.addView(kBone, rowLp(1f));
        keyRow.addView(kDel, rowLp(1f));
        animCamSection.addView(keyRow);

        animCamSection.addView(buttonGrid(Strings.interpNames(), 4, idx -> {
            curAnimInterp = idx;
            runResultAndSync(() -> NativeBridge.animSetInterp(idx));
            refreshGraphEditor();
        }, 0xFF2A3B2E));
        animCamSection.addView(smallLabel(Strings.t("Shape Keys (v4.4)", "مفاتيح الشكل (v4.4)")));
        String[] skNames = {
                Strings.t("+Key", "+مفتاح"),
                Strings.t("100%", "100%"),
                Strings.t("0%", "0%"),
                Strings.t("Clear", "مسح")
        };
        animCamSection.addView(buttonGrid(skNames, 4, idx -> {
            switch (idx) {
                case 0: runResultAndSync(() -> NativeBridge.addShapeKey("")); break;
                case 1: runResultAndSync(() -> NativeBridge.setShapeKeyWeight(1, 1.0f)); break;
                case 2: runResultAndSync(() -> NativeBridge.setShapeKeyWeight(1, 0.0f)); break;
                default: runResultAndSync(NativeBridge::clearShapeKeys); break;
            }
        }, 0xFF31443A));

        animCamSection.addView(smallLabel(Strings.t("NLA Clips (v4.8)", "مقاطع الحركة NLA (v4.8)")));
        String[] nlaNames = {
                Strings.t("Save Clip", "حفظ مقطع"),
                Strings.t("+15f", "+15 إطار"),
                Strings.t("+30f", "+30 إطار"),
                Strings.t("Clear", "مسح")
        };
        animCamSection.addView(buttonGrid(nlaNames, 4, idx -> {
            switch (idx) {
                case 0: runResultAndSync(() -> NativeBridge.saveNlaClip("")); break;
                case 1: runResultAndSync(() -> NativeBridge.applyNlaClip(0, 15.0f)); break;
                case 2: runResultAndSync(() -> NativeBridge.applyNlaClip(0, 30.0f)); break;
                default: runResultAndSync(NativeBridge::clearNlaClips); break;
            }
        }, 0xFF3E3148));

        TextView dopeBtn = fullWidthButton(
                Strings.t("Open Dope Sheet (v6.7)", "فتح جدول الحركة Dope Sheet (v6.7)"),
                0xFF2B463A, 0xFF9EFFCC);
        dopeBtn.setOnClickListener(v -> showDopeSheetDialog());
        animCamSection.addView(dopeBtn);

        TextView gpBtn = fullWidthButton(
                Strings.t("Grease Pencil 2D (v6.9)", "القلم الحر Grease Pencil 2D (v6.9)"),
                0xFF4A3520, COL_ORANGE);
        gpBtn.setOnClickListener(v -> toggleGreasePencil());
        animCamSection.addView(gpBtn);

        wsAnimCam = animCamSection;
        content.addView(animCamSection);

        // --- PHASE 14 (v1.5): SIMULATION & PROCEDURAL ---
        LinearLayout simProcSection = new LinearLayout(this);
        simProcSection.setOrientation(LinearLayout.VERTICAL);
        simProcSection.addView(sectionHeader(Strings.secSimProc()));

        LinearLayout spRow1 = new LinearLayout(this);
        TextView terrBtn = chipButton(Strings.terrainBtn(), 0xFF2E4D2B, 0xFFD9FFCC);
        terrBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.addTerrainObject(28, 2.2f, 7)));
        TextView gnBtn = chipButton(Strings.geoNodesBtn(), 0xFF314C5E, Color.WHITE);
        gnBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.runGeoNodesLite(64, 1.9f, 42)));
        TextView scBtn = chipButton(Strings.scatterBtn(), COL_BTN, COL_TEXT);
        scBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.scatterActiveObject(36, 5.5f, 11)));
        spRow1.addView(terrBtn, rowLp(1f));
        spRow1.addView(gnBtn, rowLp(1f));
        spRow1.addView(scBtn, rowLp(1f));
        simProcSection.addView(spRow1);

        LinearLayout spRow2 = new LinearLayout(this);
        TextView tRaiseBtn = chipButton(Strings.terrainBrushBtn() + " +", COL_BTN, 0xFFB5FF9E);
        tRaiseBtn.setOnClickListener(v -> {
            glView.queueEvent(() -> NativeBridge.setTerrainBrushRaise(true));
            runResultAndSync(() -> NativeBridge.sculptTerrainAtCursor(1.8f, 0.35f));
        });
        TextView tLowerBtn = chipButton(Strings.terrainBrushBtn() + " -", COL_BTN, 0xFFFFB89E);
        tLowerBtn.setOnClickListener(v -> {
            glView.queueEvent(() -> NativeBridge.setTerrainBrushRaise(false));
            runResultAndSync(() -> NativeBridge.sculptTerrainAtCursor(1.8f, 0.35f));
        });
        spRow2.addView(tRaiseBtn, rowLp(1f));
        spRow2.addView(tLowerBtn, rowLp(1f));
        simProcSection.addView(spRow2);

        LinearLayout spRow3 = new LinearLayout(this);
        TextView rbBtn = chipButton(Strings.addRigidBtn(), 0xFF4F3824, 0xFFFFDFB5);
        rbBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.addRigidBodyActive(false)));
        TextView stepRbBtn = chipButton(Strings.stepSimBtn(), COL_BTN, COL_CYAN);
        stepRbBtn.setOnClickListener(v -> runAndSync(() -> {
            for (int k = 0; k < 5; k++) NativeBridge.stepRigidBodies(0.033f);
        }));
        TextView bakeBtn = chipButton(Strings.bakeKeysBtn(), 0xFF5A4218, 0xFFFFE599);
        bakeBtn.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.bakeRigidToKeyframes(40));
            refreshGraphEditor();
        });
        spRow3.addView(rbBtn, rowLp(1.1f));
        spRow3.addView(stepRbBtn, rowLp(1f));
        spRow3.addView(bakeBtn, rowLp(1f));
        simProcSection.addView(spRow3);

        LinearLayout spRow4 = new LinearLayout(this);
        TextView clBtn = chipButton(Strings.addClothBtn(), 0xFF5B2C38, Color.WHITE);
        clBtn.setOnClickListener(v -> runResultAndSync(NativeBridge::addClothObject));
        TextView stClBtn = chipButton(Strings.stepClothBtn(), COL_BTN, 0xFFFFB0C2);
        stClBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.stepClothSims(8)));
        spRow4.addView(clBtn, rowLp(1f));
        spRow4.addView(stClBtn, rowLp(1f));
        simProcSection.addView(spRow4);
        simProcSection.addView(smallLabel(Strings.t("Colliders & Particles (v4.5)", "التصادم والجسيمات (v4.5)")));
        String[] cpNames = {
                Strings.t("Box", "مكعب"),
                Strings.t("Sphere", "كرة"),
                Strings.t("Capsule", "كبسولة"),
                Strings.t("Burst x12", "جسيمات ×12")
        };
        simProcSection.addView(buttonGrid(cpNames, 4, idx -> {
            if (idx == 3) {
                runResultAndSync(() -> NativeBridge.spawnParticleBurst(12));
            } else {
                final int sid = idx;
                runResultAndSync(() -> NativeBridge.setActiveCollider(sid));
            }
        }, 0xFF423828));

        simProcSection.addView(smallLabel(Strings.t("GeoNodes Presets (v5.0)", "قوالب العقد الهندسية (v5.0)")));
        String[] gnNames = {
                Strings.t("Forest", "غابة"),
                Strings.t("Spiral", "حلزوني"),
                Strings.t("Crystal", "كريستال"),
                Strings.t("Canyon", "وادي")
        };
        simProcSection.addView(buttonGrid(gnNames, 4, idx -> {
            final int p = idx;
            runResultAndSync(() -> NativeBridge.runGeoNodesPreset(p));
        }, 0xFF2B463C));

        TextView gnGraphBtn = fullWidthButton(
                Strings.t("GeoNodes Builder (v7.0)", "محرر العقد الهندسية GeoNodes (v7.0)"),
                0xFF2D4C5A, COL_CYAN);
        gnGraphBtn.setOnClickListener(v -> showGeoNodesBuilderDialog());
        simProcSection.addView(gnGraphBtn);

        simProcSection.addView(smallLabel(Strings.t("Fluid Water (v5.6)", "محاكاة سطح الماء (v5.6)")));
        LinearLayout fluidRow = new LinearLayout(this);
        TextView addWat = chipButton(Strings.t("+Water", "+ماء"), 0xFF1F4B6E, COL_CYAN);
        addWat.setOnClickListener(v -> runResultAndSync(NativeBridge::addFluidSurface));
        TextView stepWat = chipButton(Strings.t("Ripple Step", "تحريك الموج"), 0xFF285575, Color.WHITE);
        stepWat.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.stepFluidRipples(0.22f)));
        fluidRow.addView(addWat, rowLp(1f));
        fluidRow.addView(stepWat, rowLp(1f));
        simProcSection.addView(fluidRow);

        simProcSection.addView(smallLabel(Strings.t("Soft Body & Hair (v7.2)", "أجسام مرنة وشعر (v7.2)")));
        LinearLayout sbhRow = new LinearLayout(this);
        TextView hairBtn = chipButton(Strings.t("+Hair Curves", "+خصل شعر"), 0xFF4A3520, COL_ORANGE);
        hairBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.addHairCurves(48, 0.95f)));
        TextView softBtn = chipButton(Strings.t("Soft Bounce", "ارتداد مرن"), 0xFF3E3454, Color.WHITE);
        softBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.applySoftBodyBounce(0.32f)));
        sbhRow.addView(hairBtn, rowLp(1f));
        sbhRow.addView(softBtn, rowLp(1f));
        simProcSection.addView(sbhRow);

        wsSimProc = simProcSection;
        content.addView(simProcSection);

        // --- PHASE 15 (v1.6): PATH TRACER, COMPOSITOR & DESKTOP BRIDGE ---
        LinearLayout renderBridgeSection = new LinearLayout(this);
        renderBridgeSection.setOrientation(LinearLayout.VERTICAL);
        renderBridgeSection.addView(sectionHeader(Strings.secRenderBridge()));

        LinearLayout rbRow1 = new LinearLayout(this);
        TextView ptBtn = chipButton(Strings.pathTraceBtn(), 0xFF3E3168, Color.WHITE);
        ptBtn.setOnClickListener(v -> runPathTraceDialog(false));
        TextView ptABtn = chipButton(Strings.pathTraceAlphaBtn(), 0xFF284858, Color.WHITE);
        ptABtn.setOnClickListener(v -> runPathTraceDialog(true));
        rbRow1.addView(ptBtn, rowLp(1f));
        rbRow1.addView(ptABtn, rowLp(1f));
        renderBridgeSection.addView(rbRow1);

        LinearLayout expAnimRow = new LinearLayout(this);
        TextView animGlbBtn = chipButton(Strings.t("Anim GLB", "GLB متحرك"), 0xFF2D5944, Color.WHITE);
        animGlbBtn.setOnClickListener(v -> shareGeneratedFile("animated_scene.glb", "model/gltf-binary", NativeBridge::exportAnimatedGlb));
        TextView pngSeqBtn = chipButton(Strings.t("PNG Seq", "تسلسل PNG"), 0xFF3A4468, Color.WHITE);
        pngSeqBtn.setOnClickListener(v -> shareGeneratedFile("anim_frames.zip", "application/zip", () -> NativeBridge.exportPngSequenceZip(240, 180, 6, 2)));
        TextView mp4Btn = chipButton(Strings.t("MP4 Video", "فيديو MP4"), 0xFF5E3342, Color.WHITE);
        mp4Btn.setOnClickListener(v -> exportMp4VideoAsync());
        expAnimRow.addView(animGlbBtn, rowLp(1f));
        expAnimRow.addView(pngSeqBtn, rowLp(1f));
        expAnimRow.addView(mp4Btn, rowLp(1f));
        renderBridgeSection.addView(expAnimRow);

        TextView gpuInstBtn = fullWidthButton(Strings.t("GPU Instanced Scatter (512× · 1 Draw Call)", "توزيع GPU فوري (512× · دفعة واحدة)"), 0xFF28554A, 0xFFD2FFE8);
        gpuInstBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.scatterGpuInstanced(512, 10.0f, 19)));
        renderBridgeSection.addView(gpuInstBtn);

        TextView bridgeBtn = fullWidthButton(Strings.sendBridgeBtn(), 0xFF2D4C5A, Color.WHITE);
        bridgeBtn.setOnClickListener(v -> showDesktopBridgeDialog());
        renderBridgeSection.addView(bridgeBtn);
        TextView ttBtn = fullWidthButton(
                Strings.t("Bake Turntable 360° (60f · v4.9)", "دوران عرض 360° (60 إطار · v4.9)"),
                0xFF2D4C46, 0xFF9EFFCC);
        ttBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.bakeTurntableKeyframes(60)));
        renderBridgeSection.addView(ttBtn);

        TextView pbrZipBtn = fullWidthButton(
                Strings.t("Export PBR Bundle ZIP (Unity/Unreal · v5.1)", "تصدير حزمة PBR مضغوطة ZIP (v5.1)"),
                0xFF3E355A, Color.WHITE);
        pbrZipBtn.setOnClickListener(v -> {
            toast(Strings.t("Packing PBR Bundle ZIP...", "جارٍ تجهيز حزمة PBR ZIP..."));
            glView.queueEvent(() -> {
                final byte[] zip = NativeBridge.exportPbrBundleZip();
                runOnUiThread(() -> showSaveOrShareDialog("blender_rs_pbr_bundle.zip", "application/zip", zip));
            });
        });
        renderBridgeSection.addView(pbrZipBtn);

        renderBridgeSection.addView(smallLabel(Strings.t("AOV Passes (v5.3)", "تمريرات AOV (v5.3)")));
        String[] aovNames = {
                Strings.t("Depth", "العمق"),
                Strings.t("Normal", "الاتجاهات"),
                Strings.t("AO Mask", "قناع AO")
        };
        renderBridgeSection.addView(buttonGrid(aovNames, 3, idx -> {
            final int pass = idx;
            final String label = aovNames[idx];
            toast(Strings.t("Rendering AOV: ", "جارٍ تصيير: ") + label);
            new Thread(() -> {
                final byte[] png = NativeBridge.renderAovPng(pass, 384, 272);
                runOnUiThread(() -> {
                    if (png == null || png.length < 24) {
                        showErrorDialog("AOV", "Render returned empty image.");
                        return;
                    }
                    android.graphics.Bitmap bmp = android.graphics.BitmapFactory.decodeByteArray(png, 0, png.length);
                    android.widget.ImageView iv = new android.widget.ImageView(this);
                    iv.setAdjustViewBounds(true);
                    iv.setImageBitmap(bmp);
                    iv.setPadding(dp(8), dp(8), dp(8), dp(8));
                    String fname = pass == 0 ? "aov_depth.png" : (pass == 1 ? "aov_normal.png" : "aov_ao.png");
                    new AlertDialog.Builder(this)
                            .setTitle("AOV: " + label + " (384x272)")
                            .setView(iv)
                            .setPositiveButton(Strings.t("Save / Share", "حفظ / مشاركة"), (d, w) ->
                                    showSaveOrShareDialog(fname, "image/png", png))
                            .setNegativeButton(Strings.close(), null)
                            .show();
                });
            }).start();
        }, 0xFF284252));

        LinearLayout usdPackRow = new LinearLayout(this);
        TextView usdaBtn = chipButton(Strings.t("Export .usda (v5.4)", "تصدير .usda (v5.4)"), 0xFF2D4652, COL_CYAN);
        usdaBtn.setOnClickListener(v -> {
            toast(Strings.t("Exporting OpenUSD (.usda)...", "جارٍ تصدير OpenUSD..."));
            glView.queueEvent(() -> {
                final String usda = NativeBridge.exportUsda();
                runOnUiThread(() -> showSaveOrShareDialog("scene.usda", "text/plain",
                        usda.getBytes(StandardCharsets.UTF_8)));
            });
        });
        TextView bpackBtn = chipButton(Strings.t("Export .bpack (v5.5)", "حزمة .bpack (v5.5)"), 0xFF42365A, Color.WHITE);
        bpackBtn.setOnClickListener(v -> {
            toast(Strings.t("Packing .bpack...", "جارٍ تجهيز حزمة .bpack..."));
            glView.queueEvent(() -> {
                final byte[] pack = NativeBridge.exportBpackZip();
                runOnUiThread(() -> showSaveOrShareDialog("project.bpack.zip", "application/zip", pack));
            });
        });
        usdPackRow.addView(usdaBtn, rowLp(1f));
        usdPackRow.addView(bpackBtn, rowLp(1f));
        renderBridgeSection.addView(usdPackRow);

        renderBridgeSection.addView(smallLabel(Strings.t("Color Management (v5.7)", "إدارة الألوان (v5.7)")));
        String[] cmNames = {"Std", "Filmic", "AgX", "ACES"};
        renderBridgeSection.addView(buttonGrid(cmNames, 4, idx -> {
            final int m = idx;
            runResultAndSync(() -> NativeBridge.setColorManagement(m));
        }, 0xFF3E3524));

        renderBridgeSection.addView(smallLabel(Strings.t("Cinematic Look (v5.8)", "المظهر السينمائي (v5.8)")));
        String[] cinNames = {
                Strings.t("Clean", "صافي"),
                Strings.t("Cinema", "سينما"),
                Strings.t("Dreamy", "حالم"),
                Strings.t("Noir", "داكن")
        };
        renderBridgeSection.addView(buttonGrid(cinNames, 4, idx -> {
            final int p = idx;
            runResultAndSync(() -> NativeBridge.setCinematicPreset(p));
        }, 0xFF3E2D44));

        TextView compGraphBtn = fullWidthButton(
                Strings.t("Compositor Nodes (v7.1)", "عقد المعالجة اللاحقة Compositor (v7.1)"),
                0xFF2B463A, 0xFF9EFFCC);
        compGraphBtn.setOnClickListener(v -> showCompositorChainDialog());
        renderBridgeSection.addView(compGraphBtn);

        TextView vseBtn = fullWidthButton(
                Strings.t("Video Sequencer VSE (v7.3)", "محرر الفيديو VSE (v7.3)"),
                0xFF3E2D44, Color.WHITE);
        vseBtn.setOnClickListener(v -> showVseDialog());
        renderBridgeSection.addView(vseBtn);

        wsRenderBridge = renderBridgeSection;
        content.addView(renderBridgeSection);

        // --- PHASE 16 (v2.0): ASSET BROWSER, SCRIPT ENGINE & PROFILER HUD ---
        LinearLayout v2Section = new LinearLayout(this);
        v2Section.setOrientation(LinearLayout.VERTICAL);
        v2Section.addView(sectionHeader(Strings.secV2()));
        v2Section.addView(buttonGrid(Strings.assetNames(), 3, idx ->
                runResultAndSync(() -> NativeBridge.spawnAssetPreset(idx)), 0xFF2A3B48));
        LinearLayout v2Row = new LinearLayout(this);
        TextView scriptBtn = chipButton(Strings.scriptBtn(), 0xFF3A3058, Color.WHITE);
        scriptBtn.setOnClickListener(v -> showScriptDialog());
        TextView profBtn = chipButton(Strings.profilerBtn(), 0xFF2B463A, 0xFF9EFFCC);
        profBtn.setOnClickListener(v -> toggleProfilerHud());
        v2Row.addView(scriptBtn, rowLp(1f));
        v2Row.addView(profBtn, rowLp(1f));
        v2Section.addView(v2Row);

        LinearLayout v2Row2 = new LinearLayout(this);
        TextView saveAssetBtn = chipButton(Strings.t("Save Asset", "حفظ كأصل"), 0xFF28554A, Color.WHITE);
        saveAssetBtn.setOnClickListener(v -> saveUserAssetAsync());
        TextView myAssetsBtn = chipButton(Strings.t("My Assets", "أصولي المحفوظة"), 0xFF334A66, Color.WHITE);
        myAssetsBtn.setOnClickListener(v -> showUserAssetsDialog());
        v2Row2.addView(saveAssetBtn, rowLp(1f));
        v2Row2.addView(myAssetsBtn, rowLp(1f));
        v2Section.addView(v2Row2);

        LinearLayout v2Row3 = new LinearLayout(this);
        TextView splitBtn = chipButton(Strings.t("Split View", "منظور مزدوج"), 0xFF423A68, Color.WHITE);
        splitBtn.setOnClickListener(v -> showSplitViewDialog(2));
        TextView settingsBtn = chipButton(Strings.t("Settings", "الإعدادات"), 0xFF3E4452, Color.WHITE);
        settingsBtn.setOnClickListener(v -> showSettingsDialog());
        v2Row3.addView(splitBtn, rowLp(1f));
        v2Row3.addView(settingsBtn, rowLp(1f));
        v2Section.addView(v2Row3);

        v2Section.addView(sectionHeader(Strings.t("VULKAN & COMPUTE (v3.5)", "محرك Vulkan والحوسبة (v3.5)")));
        LinearLayout vkRow = new LinearLayout(this);
        TextView vkProbeBtn = chipButton(Strings.t("Probe Vulkan", "فحص Vulkan"), 0xFF5A2E42, Color.WHITE);
        vkProbeBtn.setOnClickListener(v -> showVulkanInfoDialog());
        TextView vkUseBtn = chipButton(Strings.t("Compute Mode", "تفعيل الحوسبة"), 0xFF284858, COL_CYAN);
        vkUseBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.setGfxBackend(1)));
        vkRow.addView(vkProbeBtn, rowLp(1f));
        vkRow.addView(vkUseBtn, rowLp(1f));
        v2Section.addView(vkRow);

        LinearLayout cmpRow = new LinearLayout(this);
        TextView cSmooth = chipButton(Strings.t("Smooth", "تنعيم"), COL_BTN, 0xFF9EFFCC);
        cSmooth.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.runComputeKernel(0)));
        TextView cPhys = chipButton(Strings.t("Physics", "فيزياء"), COL_BTN, 0xFFFFDFB5);
        cPhys.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.runComputeKernel(1)));
        TextView cAo = chipButton(Strings.t("Bake AO", "إضاءة AO"), COL_BTN, COL_CYAN);
        cAo.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.runComputeKernel(2)));
        cmpRow.addView(cSmooth, rowLp(1f));
        cmpRow.addView(cPhys, rowLp(1f));
        cmpRow.addView(cAo, rowLp(1f));
        v2Section.addView(cmpRow);

        TextView benchBtn = fullWidthButton(
                Strings.t("Benchmark: GPU vs CPU (4096x16)", "قياس السرعة: GPU مقابل CPU (4096×16)"),
                0xFF2D3E52, 0xFFFFE59E);
        benchBtn.setOnClickListener(v -> runBenchmarkDialog());
        v2Section.addView(benchBtn);

        TextView diagBtn = fullWidthButton(
                Strings.t("Studio Diagnostics (v6.0)", "تقرير تشخيص الاستوديو (v6.0)"),
                0xFF2B463A, 0xFF9EFFCC);
        diagBtn.setOnClickListener(v -> glView.queueEvent(() -> {
            final String report = NativeBridge.getStudioDiagnostics();
            runOnUiThread(() -> {
                TextView tv = new TextView(this);
                tv.setText(report);
                tv.setTypeface(Typeface.MONOSPACE);
                tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
                tv.setTextColor(0xFFD6E4F0);
                tv.setTextIsSelectable(true);
                tv.setPadding(dp(12), dp(12), dp(12), dp(12));
                new AlertDialog.Builder(this)
                        .setTitle(Strings.t("Studio Diagnostics (v6.0.0)", "تشخيص الاستوديو (v6.0.0)"))
                        .setView(tv)
                        .setPositiveButton(Strings.close(), null)
                        .show();
            });
        }));
        v2Section.addView(diagBtn);

        v2Section.addView(sectionHeader(Strings.t("DESKTOP BRIDGE v2 (v6.0)", "جسر سطح المكتب v2 (v6.0)")));
        LinearLayout bridgeV2Row = new LinearLayout(this);
        bridgeV2Row.setOrientation(LinearLayout.HORIZONTAL);
        TextView bridgeJsonBtn = chipButton(
                Strings.t("Bridge v2 JSON", "تصدير JSON v2"), 0xFF2D4652, COL_CYAN);
        bridgeJsonBtn.setOnClickListener(v -> {
            toast(Strings.t("Generating Desktop Bridge v2 JSON...", "جارٍ إنشاء ملف جسر سطح المكتب v2..."));
            glView.queueEvent(() -> {
                final String json = NativeBridge.exportDesktopBridgeV2Json();
                runOnUiThread(() -> showSaveOrShareDialog("DesktopBridge_v2.json", "application/json",
                        json.getBytes(StandardCharsets.UTF_8)));
            });
        });
        TextView bridgePyBtn = chipButton(
                Strings.t("Blender .py Sync", "سكربت Blender .py"), 0xFF4C3A26, COL_ORANGE);
        bridgePyBtn.setOnClickListener(v -> {
            toast(Strings.t("Generating Blender Python sync script...", "جارٍ إنشاء سكربت مزامنة Blender..."));
            glView.queueEvent(() -> {
                final String py = NativeBridge.exportBlenderSyncPy();
                runOnUiThread(() -> showSaveOrShareDialog("SyncToBlender.py", "text/plain",
                        py.getBytes(StandardCharsets.UTF_8)));
            });
        });
        bridgeV2Row.addView(bridgeJsonBtn, rowLp(1f));
        bridgeV2Row.addView(bridgePyBtn, rowLp(1f));
        v2Section.addView(bridgeV2Row);

        wsV2Section = v2Section;
        content.addView(v2Section);

        // --- MATERIAL ---
        wsMaterialGroup = new LinearLayout(this);
        wsMaterialGroup.setOrientation(LinearLayout.VERTICAL);
        wsMaterialGroup.addView(sectionHeader(Strings.secMaterial()));
        LinearLayout swatchRow1 = new LinearLayout(this);
        swatchRow1.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout swatchRow2 = new LinearLayout(this);
        swatchRow2.setOrientation(LinearLayout.HORIZONTAL);
        for (int i = 0; i < COLOR_SWATCHES.length; i++) {
            final float[] c = COLOR_SWATCHES[i];
            View sw = new View(this);
            int rgb = Color.rgb((int) (c[0] * 255), (int) (c[1] * 255), (int) (c[2] * 255));
            sw.setBackground(roundBox(rgb, dp(6), 0x55FFFFFF));
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(0, dp(24), 1f);
            slp.setMargins(dp(3), dp(3), dp(3), dp(3));
            sw.setLayoutParams(slp);
            sw.setOnClickListener(v -> {
                curColor = new float[]{c[0], c[1], c[2]};
                pushMaterial(true);
            });
            if (i < 4) swatchRow1.addView(sw);
            else swatchRow2.addView(sw);
        }
        wsMaterialGroup.addView(swatchRow1);
        wsMaterialGroup.addView(swatchRow2);

        wsMaterialGroup.addView(smallLabel(Strings.metallic()));
        metallicBar = new SeekBar(this);
        metallicBar.setMax(100);
        metallicBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {
                if (!updatingSliders) glView.queueEvent(NativeBridge::pushMaterialUndo);
            }
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curMetallic = p / 100f;
                    pushMaterial(false);
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) {
                hasUnsavedChanges = true;
                syncState();
            }
        });
        wsMaterialGroup.addView(metallicBar);

        wsMaterialGroup.addView(smallLabel(Strings.roughness()));
        roughnessBar = new SeekBar(this);
        roughnessBar.setMax(100);
        roughnessBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onStartTrackingTouch(SeekBar s) {
                if (!updatingSliders) glView.queueEvent(NativeBridge::pushMaterialUndo);
            }
            @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curRoughness = Math.max(0.05f, p / 100f);
                    pushMaterial(false);
                }
            }
            @Override public void onStopTrackingTouch(SeekBar s) {
                hasUnsavedChanges = true;
                syncState();
            }
        });
        wsMaterialGroup.addView(roughnessBar);
        content.addView(wsMaterialGroup);

        scroll.addView(content);
        container.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));
        return container;
    }

    private void applyWorkspaceFilter() {
        for (int i = 0; i < workspaceBtns.length; i++) {
            if (workspaceBtns[i] != null) {
                highlightChip(workspaceBtns[i], i == activeWorkspace);
            }
        }
        int ws = activeWorkspace;
        boolean all = (ws == 0);
        setVis(wsLayoutGroup, all || ws == 1);
        setVis(wsAssetIo, all || ws == 1);
        setVis(editModeSection, all || ws == 2);
        setVis(advancedSection, all || ws == 2);
        setVis(modifierSection, all || ws == 2);
        setVis(sculptSection, all || ws == 3);
        setVis(uvSection, all || ws == 4);
        setVis(paintSection, all || ws == 4);
        setVis(pbrSection, all || ws == 5);
        setVis(lightsEnvSection, all || ws == 5);
        setVis(wsMaterialGroup, all || ws == 1 || ws == 5);
        setVis(wsRig, all || ws == 6);
        setVis(wsAnimCam, all || ws == 6);
        setVis(wsSimProc, all || ws == 7);
        setVis(wsRenderBridge, all || ws == 7);
        setVis(wsV2Section, all || ws == 7);
    }

    private static void setVis(View v, boolean show) {
        if (v != null) v.setVisibility(show ? View.VISIBLE : View.GONE);
    }

    private View buildBottomBar() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackground(roundBox(COL_PANEL, dp(8), COL_PANEL_BORDER));
        bar.setPadding(dp(8), dp(2), dp(6), dp(2));

        statsText = new TextView(this);
        statsText.setTextColor(COL_TEXT);
        statsText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.2f);
        statsText.setTypeface(Typeface.MONOSPACE);
        statsText.setSingleLine(true);
        statsText.setMaxLines(1);
        statsText.setIncludeFontPadding(false);
        statsText.setEllipsize(android.text.TextUtils.TruncateAt.END);
        bar.addView(statsText, rowLp(1.05f));

        statusText = new TextView(this);
        statusText.setTextColor(COL_ORANGE);
        statusText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.2f);
        statusText.setSingleLine(true);
        statusText.setMaxLines(1);
        statusText.setIncludeFontPadding(false);
        statusText.setEllipsize(android.text.TextUtils.TruncateAt.END);
        statusText.setGravity(Gravity.END);
        bar.addView(statusText, rowLp(0.85f));

        TextView logBtn = new TextView(this);
        logBtn.setText(Strings.t("LOG", "سجل"));
        logBtn.setTextColor(COL_CYAN);
        logBtn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 8.8f);
        logBtn.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        logBtn.setIncludeFontPadding(false);
        logBtn.setGravity(Gravity.CENTER);
        logBtn.setPadding(dp(7), dp(3), dp(7), dp(3));
        logBtn.setBackground(roundBox(0xFF1F3640, dp(5), 0x662CE3F5));
        LinearLayout.LayoutParams logLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        logLp.setMarginStart(dp(6));
        logBtn.setLayoutParams(logLp);
        logBtn.setOnClickListener(v -> showLogsDialog());
        bar.addView(logBtn);

        bar.setOnClickListener(v -> showLogsDialog());

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                dp(28)
        );
        lp.gravity = Gravity.BOTTOM;
        lp.leftMargin = dp(8);
        lp.rightMargin = dp(8);
        lp.bottomMargin = dp(6);
        bar.setLayoutParams(lp);
        return bar;
    }

    private void pushMaterial(boolean recordUndo) {
        hasUnsavedChanges = true;
        final float r = curColor[0], g = curColor[1], b = curColor[2];
        final float m = curMetallic, ro = curRoughness;
        glView.queueRenderAction(() -> {
            if (recordUndo) {
                NativeBridge.pushMaterialUndo();
            }
            NativeBridge.setMaterial(r, g, b, m, ro);
            if (recordUndo) {
                final String json = NativeBridge.getStateJson();
                runOnUiThread(() -> applyStateJson(json));
            }
        });
    }

    private void syncState() {
        if (glView == null) return;
        glView.queueEvent(() -> {
            final String json = NativeBridge.getStateJson();
            runOnUiThread(() -> applyStateJson(json));
        });
    }

    private void applyStateJson(String raw) {
        try {
            JSONObject s = new JSONObject(raw);
            lastStateObj = s;

            curShading = s.optInt("shading", 1);
            int tool = s.optInt("tool", 1);
            int axis = s.optInt("axis", 0);
            boolean ortho = s.optBoolean("ortho", false);
            boolean grid = s.optBoolean("grid", true);
            curUpAxis = s.optInt("upAxis", 0);
            curSpace = s.optInt("space", 0);
            curMode = s.optInt("mode", 0);
            curEditElem = s.optInt("editElem", 2);
            String editStats = s.optString("editStats", "");
            curPropEnabled = s.optBoolean("propEnabled", false);
            curPropRadius = (float) s.optDouble("propRadius", 1.25);
            curPropFalloff = s.optInt("propFalloff", 0);
            curHasCurve = s.optBoolean("hasCurve", false);
            curCurveBevel = (float) s.optDouble("curveBevel", 0.14);
            curCurveRes = s.optInt("curveRes", 24);
            curCurveClosed = s.optBoolean("curveClosed", false);
            curMultiSelect = s.optBoolean("multiSelect", false);
            curSnapEnabled = s.optBoolean("snapEnabled", false);
            curSnapMove = (float) s.optDouble("snapMove", 0.5);
            curSnapRot = (float) s.optDouble("snapRot", 15.0);
            curSnapScale = (float) s.optDouble("snapScale", 0.1);
            boolean canUndo = s.optBoolean("canUndo", false);
            boolean canRedo = s.optBoolean("canRedo", false);

            int verts = s.optInt("verts", 0);
            int tris = s.optInt("tris", 0);
            int count = s.optInt("count", 0);
            int selCount = s.optInt("selCount", 0);
            int fps = s.optInt("fps", 60);
            String selName = s.optString("selName", "-");
            String status = s.optString("status", "");
            String dragLabel = s.optString("dragLabel", "");

            boolean inEdit = curMode == 1;
            boolean inSculpt = curMode == 2;
            boolean inVpt = curMode == 3;
            boolean inTpt = curMode == 4;
            boolean inPaint = inVpt || inTpt;
            boolean inObj = curMode == 0;
            String modeTag = inEdit && !editStats.isEmpty() ? ("  |  " + editStats)
                    : (inSculpt ? "  |  SCULPT" : (inVpt ? "  |  VPAINT" : (inTpt ? "  |  TPAINT" : "")));
            statsText.setText(String.format(Locale.US,
                    "Obj:%d  Sel:%d  V:%d  T:%d  [%s]%s  %d FPS",
                    count, selCount, verts, tris, selName.isEmpty() ? "-" : selName, modeTag, fps));
            statusText.setText(status);
            if (status != null && !status.isEmpty() && !status.equals(lastLoggedStatus)) {
                lastLoggedStatus = status;
                recordLog(status.toLowerCase(Locale.ROOT).contains("err") ? "ERR" : "STS", status);
            }

            glView.setCurrentTool(tool);
            glView.setInteractionMode(curMode);
            String modeLabel = inEdit ? Strings.modeEdit()
                    : (inSculpt ? Strings.modeSculpt()
                    : (inVpt ? Strings.modeVertexPaint()
                    : (inTpt ? Strings.modeTexPaint() : Strings.modeObj())));
            modeToggleBtn.setText(modeLabel);
            if (inSculpt || inPaint) {
                modeToggleBtn.setBackground(roundBox(inPaint ? 0xFF4F2B5A : 0xFF1F4E5F, dp(6), inPaint ? 0xFFE680FF : COL_CYAN));
                modeToggleBtn.setTextColor(inPaint ? 0xFFFFB8FF : COL_CYAN);
            } else {
                highlightChip(modeToggleBtn, inEdit);
            }
            editRailGroup.setVisibility(inEdit ? View.VISIBLE : View.GONE);
            for (int i = 0; i < 3; i++) highlightChip(editElemBtns[i], i == curEditElem);
            highlightChip(propRailBtn, curPropEnabled);

            if (editModeSection != null) editModeSection.setVisibility(inEdit ? View.VISIBLE : View.GONE);
            if (advancedSection != null) advancedSection.setVisibility(inObj ? View.VISIBLE : View.GONE);
            if (modifierSection != null) modifierSection.setVisibility(inObj ? View.VISIBLE : View.GONE);
            if (sculptSection != null) sculptSection.setVisibility(inSculpt ? View.VISIBLE : View.GONE);
            if (uvSection != null) uvSection.setVisibility((inObj || inEdit) ? View.VISIBLE : View.GONE);
            if (paintSection != null) paintSection.setVisibility(inPaint ? View.VISIBLE : View.GONE);
            if (activeCurveSection != null) activeCurveSection.setVisibility(inObj && curHasCurve ? View.VISIBLE : View.GONE);
            if (editStatsBadge != null) editStatsBadge.setText(editStats);

            JSONObject uvObj = s.optJSONObject("uv");
            if (uvObj != null) {
                curUvChecker = uvObj.optBoolean("checker", false);
                if (uvStatsBadge != null) {
                    uvStatsBadge.setText(String.format(Locale.US,
                            "%s (%d/%d)  |  Seams: %d",
                            uvObj.optString("name", "UVMap"),
                            uvObj.optInt("active", 0) + 1,
                            uvObj.optInt("count", 1),
                            uvObj.optInt("seams", 0)));
                }
                if (uvEditorView != null) uvEditorView.setShowChecker(curUvChecker);
            }

            JSONObject pObj = s.optJSONObject("paint");
            if (pObj != null) {
                JSONArray pc = pObj.optJSONArray("color");
                if (pc != null && pc.length() == 3) {
                    curPaintColor = new float[]{(float) pc.optDouble(0), (float) pc.optDouble(1), (float) pc.optDouble(2)};
                }
                curPaintRadius = (float) pObj.optDouble("radius", 0.45);
                curPaintStrength = (float) pObj.optDouble("strength", 0.75);
                curPaintBlend = pObj.optInt("blend", 0);
                curPaintAlpha = pObj.optInt("alpha", 0);
                curPaintTool = pObj.optInt("tool", 0);
                curPaintSymX = pObj.optBoolean("symX", true);
                curPaintSymY = pObj.optBoolean("symY", false);
                curPaintSymZ = pObj.optBoolean("symZ", false);
                curPaintPressure = pObj.optBoolean("pressure", true);
            }

            updatingSliders = true;
            if (uvCheckerBox != null) uvCheckerBox.setChecked(curUvChecker);
            for (int i = 0; i < paintToolBtns.length; i++) if (paintToolBtns[i] != null) highlightChip(paintToolBtns[i], i == curPaintTool);
            for (int i = 0; i < paintBlendBtns.length; i++) if (paintBlendBtns[i] != null) highlightChip(paintBlendBtns[i], i == curPaintBlend);
            for (int i = 0; i < paintAlphaBtns.length; i++) if (paintAlphaBtns[i] != null) highlightChip(paintAlphaBtns[i], i == curPaintAlpha);
            if (paintSymBtns[0] != null) highlightChip(paintSymBtns[0], curPaintSymX);
            if (paintSymBtns[1] != null) highlightChip(paintSymBtns[1], curPaintSymY);
            if (paintSymBtns[2] != null) highlightChip(paintSymBtns[2], curPaintSymZ);
            if (paintRadiusBar != null) paintRadiusBar.setProgress(Math.max(0, Math.min(29, Math.round((curPaintRadius - 0.1f) * 10f))));
            if (paintStrengthBar != null) paintStrengthBar.setProgress(Math.max(2, Math.min(100, Math.round(curPaintStrength * 100f))));
            if (paintPressureBox != null) paintPressureBox.setChecked(curPaintPressure);
            updatingSliders = false;

            JSONObject pbrObj = s.optJSONObject("pbr");
            if (pbrObj != null) {
                curPbrEmStr = (float) pbrObj.optDouble("emStr", 0.0);
                curPbrAo = (float) pbrObj.optDouble("ao", 1.0);
                curPbrNormStr = (float) pbrObj.optDouble("normStr", 0.0);
                curPbrAlpha = (float) pbrObj.optDouble("alpha", 1.0);
                curPbrAlphaMode = pbrObj.optInt("alphaMode", 0);
                curPbrCutoff = (float) pbrObj.optDouble("cutoff", 0.5);
                curPbrProc = pbrObj.optInt("proc", 0);
                curPbrProcScale = (float) pbrObj.optDouble("procScale", 6.0);
                curShaderPreset = pbrObj.optInt("shader", 0);
                JSONArray c2 = pbrObj.optJSONArray("c2");
                if (c2 != null && c2.length() == 3) {
                    curPbrC2 = new float[]{(float) c2.optDouble(0), (float) c2.optDouble(1), (float) c2.optDouble(2)};
                }
                if (matSlotBadge != null) {
                    matSlotBadge.setText(String.format(Locale.US, "%s (%d/%d) | Tex:%s Nrm:%s",
                            pbrObj.optString("slotName", "Mat.000"),
                            pbrObj.optInt("slotIdx", 0) + 1,
                            pbrObj.optInt("slotCnt", 1),
                            pbrObj.optBoolean("hasBaseTex", false) ? "Y" : "-",
                            pbrObj.optBoolean("hasNormTex", false) ? "Y" : "-"));
                }
            }
            JSONObject lo = s.optJSONObject("lightObj");
            if (lo != null) {
                curIsLight = lo.optBoolean("isLight", false);
                if (activeLightSection != null) activeLightSection.setVisibility(curIsLight ? View.VISIBLE : View.GONE);
                if (curIsLight) {
                    curLightIntensity = (float) lo.optDouble("intensity", 8.0);
                    curLightRange = (float) lo.optDouble("range", 14.0);
                    curSpotDeg = (float) lo.optDouble("spotDeg", 36.0);
                    curAreaSize = (float) lo.optDouble("areaSize", 2.2);
                    curLightShadows = lo.optBoolean("shadows", true);
                    JSONArray lc = lo.optJSONArray("color");
                    if (lc != null && lc.length() == 3) {
                        curLightColor = new float[]{(float) lc.optDouble(0), (float) lc.optDouble(1), (float) lc.optDouble(2)};
                    }
                }
            }
            JSONObject eo = s.optJSONObject("env");
            if (eo != null) {
                curEnvMode = eo.optInt("mode", 0);
                curSunElev = (float) eo.optDouble("elev", 34.0);
                curSunAzim = (float) eo.optDouble("azim", 42.0);
                curTurbidity = (float) eo.optDouble("turb", 2.4);
                curSkyExp = (float) eo.optDouble("exp", 1.0);
                if (envStatsBadge != null) {
                    envStatsBadge.setText(String.format(Locale.US, "Env:%s | HDR:%s | SH:%d",
                            Strings.envModes()[Math.max(0, Math.min(3, curEnvMode))],
                            eo.optBoolean("hasHdr", false) ? "OK" : "-",
                            curShadowRes));
                }
            }
            JSONObject ppo = s.optJSONObject("pp");
            if (ppo != null) {
                curShadowOn = ppo.optBoolean("shadows", true);
                curShadowRes = ppo.optInt("shadowRes", 1024);
                curCatcher = ppo.optBoolean("catcher", false);
                curToneMap = ppo.optInt("toneMap", 1);
                curPpExp = (float) ppo.optDouble("exp", 1.05);
                curBloomOn = ppo.optBoolean("bloom", false);
                curBloomStr = (float) ppo.optDouble("bloomStr", 0.35);
                curSsaoOn = ppo.optBoolean("ssao", false);
                curSsaoStr = (float) ppo.optDouble("ssaoStr", 0.45);
                curVig = (float) ppo.optDouble("vig", 0.22);
                curFxaaOn = ppo.optBoolean("fxaa", true);
            }
            JSONObject rigo = s.optJSONObject("rig");
            if (rigo != null) {
                curIsArm = rigo.optBoolean("isArm", false);
                curArmXray = rigo.optBoolean("xray", true);
                curSkinned = rigo.optBoolean("skinned", false);
                curWpOn = rigo.optBoolean("wp", false);
                curWpSub = rigo.optBoolean("wpSub", false);
                curWpRad = (float) rigo.optDouble("wpRadius", 0.35);
                curWpStr = (float) rigo.optDouble("wpStr", 0.5);
                curActiveBone = rigo.optInt("active", 0);
                JSONArray bonesArr = rigo.optJSONArray("bones");
                curBoneCount = bonesArr != null ? bonesArr.length() : 0;
                JSONArray poseArr = rigo.optJSONArray("pose");
                if (poseArr != null && poseArr.length() >= 6) {
                    curBoneRx = (float) poseArr.optDouble(3, 0);
                    curBoneRy = (float) poseArr.optDouble(4, 0);
                    curBoneRz = (float) poseArr.optDouble(5, 0);
                }
                curIsCam = rigo.optBoolean("isCam", false);
                curCamFocal = (float) rigo.optDouble("focal", 50.0);
                curCamDof = rigo.optBoolean("dof", false);
                curCamFocus = (float) rigo.optDouble("focus", 6.0);
                curCamFstop = (float) rigo.optDouble("fstop", 2.8);
                curCamView = rigo.optBoolean("camView", false);
                curSafeFrames = rigo.optBoolean("safe", true);
                curAnimFrame = (float) rigo.optDouble("frame", 1.0);
                curAnimStart = rigo.optInt("start", 1);
                curAnimEnd = rigo.optInt("end", 120);
                curAnimFps = rigo.optInt("fps", 24);
                curAnimPlaying = rigo.optBoolean("playing", false);
                curAnimLoop = rigo.optBoolean("loop", true);
                curAnimAuto = rigo.optBoolean("auto", false);
                curAnimInterp = rigo.optInt("interp", 2);
                glView.setWeightPaintActive(curWpOn);
                if (rigInfoLabel != null) {
                    if (curIsArm) {
                        String bname = bonesArr != null && curActiveBone < bonesArr.length()
                                ? bonesArr.optJSONObject(curActiveBone).optString("n", "Bone")
                                : "Bone";
                        rigInfoLabel.setText(String.format("Armature: %d bone(s) | Active: %s", curBoneCount, bname));
                    } else if (curSkinned) {
                        rigInfoLabel.setText(curWpOn ? "Weight Paint ACTIVE (touch mesh)" : "Skinned Mesh (GPU LBS)");
                    } else {
                        rigInfoLabel.setText("No Armature selected");
                    }
                }
                if (rigXrayBtn != null) highlightChip(rigXrayBtn, curArmXray);
                if (rigWpBtn != null) highlightChip(rigWpBtn, curWpOn);
                if (rigWpSubBtn != null) highlightChip(rigWpSubBtn, curWpSub);
                if (camViewBtn != null) highlightChip(camViewBtn, curCamView);
                if (camSafeBtn != null) highlightChip(camSafeBtn, curSafeFrames);
                if (tlPlayBtn != null) tlPlayBtn.setText(curAnimPlaying ? "||" : "▶");
                if (tlLoopBtn != null) highlightChip(tlLoopBtn, curAnimLoop);
                if (tlAutoBtn != null) highlightChip(tlAutoBtn, curAnimAuto);
                if (tlFpsBtn != null) tlFpsBtn.setText(curAnimFps + "fps");
                if (tlFrameLabel != null) tlFrameLabel.setText(String.format("F%d", Math.round(curAnimFrame)));
                if (tlScrubBar != null) {
                    updatingSliders = true;
                    tlScrubBar.setMax(Math.max(1, curAnimEnd - curAnimStart));
                    tlScrubBar.setProgress(Math.max(0, Math.min(Math.max(1, curAnimEnd - curAnimStart), Math.round(curAnimFrame) - curAnimStart)));
                    updatingSliders = false;
                }
                if (boneRotXBar != null) {
                    updatingSliders = true;
                    boneRotXBar.setProgress(Math.max(0, Math.min(360, Math.round(curBoneRx + 180f))));
                    boneRotYBar.setProgress(Math.max(0, Math.min(360, Math.round(curBoneRy + 180f))));
                    boneRotZBar.setProgress(Math.max(0, Math.min(360, Math.round(curBoneRz + 180f))));
                    if (camFocalBar != null) camFocalBar.setProgress(Math.max(0, Math.min(180, Math.round(curCamFocal - 15f))));
                    updatingSliders = false;
                }
                if (poseListBox != null) {
                    poseListBox.removeAllViews();
                    JSONArray poses = rigo.optJSONArray("poses");
                    if (poses != null && curIsArm) {
                        for (int pi = 0; pi < poses.length(); pi++) {
                            final int idx = pi;
                            final String pname = poses.optString(pi, "Pose " + (pi + 1));
                            LinearLayout prow = new LinearLayout(this);
                            prow.setOrientation(LinearLayout.HORIZONTAL);
                            TextView applyBtn = chipButton(pname, 0xFF284252, Color.WHITE);
                            applyBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.poseApply(idx)));
                            TextView delBtn = miniChip("X", 0xFF5A2A2A, Color.WHITE);
                            delBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.poseDelete(idx)));
                            prow.addView(applyBtn, rowLp(1f));
                            prow.addView(delBtn);
                            poseListBox.addView(prow);
                        }
                    }
                }
                if (curAnimPlaying) {
                    lastAnimTickMs = android.os.SystemClock.uptimeMillis();
                    animHandler.removeCallbacks(animTickRunnable);
                    animHandler.postDelayed(animTickRunnable, 33L);
                }
            }
            updatingSliders = true;
            for (int i = 0; i < procBtns.length; i++) if (procBtns[i] != null) highlightChip(procBtns[i], i == curPbrProc);
            for (int i = 0; i < alphaModeBtns.length; i++) if (alphaModeBtns[i] != null) highlightChip(alphaModeBtns[i], i == curPbrAlphaMode);
            for (int i = 0; i < envModeBtns.length; i++) if (envModeBtns[i] != null) highlightChip(envModeBtns[i], i == curEnvMode);
            for (int i = 0; i < toneModeBtns.length; i++) if (toneModeBtns[i] != null) highlightChip(toneModeBtns[i], i == curToneMap);
            if (shadowResBtns[0] != null) highlightChip(shadowResBtns[0], curShadowRes == 512);
            if (shadowResBtns[1] != null) highlightChip(shadowResBtns[1], curShadowRes == 1024);
            if (shadowResBtns[2] != null) highlightChip(shadowResBtns[2], curShadowRes == 2048);
            if (pbrEmBar != null) pbrEmBar.setProgress(Math.max(0, Math.min(50, Math.round(curPbrEmStr * 10f))));
            if (pbrAlphaBar != null) pbrAlphaBar.setProgress(Math.max(5, Math.min(100, Math.round(curPbrAlpha * 100f))));
            if (pbrNormBar != null) pbrNormBar.setProgress(Math.max(0, Math.min(20, Math.round(curPbrNormStr * 10f))));
            if (lightIntBar != null) lightIntBar.setProgress(Math.max(0, Math.min(40, Math.round(curLightIntensity * 2f))));
            if (sunElevBar != null) sunElevBar.setProgress(Math.max(0, Math.min(90, Math.round(curSunElev))));
            if (sunAzimBar != null) sunAzimBar.setProgress(Math.max(0, Math.min(360, Math.round(curSunAzim))));
            if (expBar != null) expBar.setProgress(Math.max(2, Math.min(30, Math.round(curPpExp * 10f))));
            if (shadowOnBox != null) shadowOnBox.setChecked(curShadowOn);
            if (catcherBox != null) catcherBox.setChecked(curCatcher);
            if (bloomBox != null) bloomBox.setChecked(curBloomOn);
            if (ssaoBox != null) ssaoBox.setChecked(curSsaoOn);
            if (fxaaBox != null) fxaaBox.setChecked(curFxaaOn);
            updatingSliders = false;

            JSONObject sc = s.optJSONObject("sculpt");
            if (sc != null) {
                curSculptBrush = sc.optInt("brush", 0);
                curSculptRadius = (float) sc.optDouble("radius", 0.65);
                curSculptStrength = (float) sc.optDouble("strength", 0.45);
                curSculptInvert = sc.optBoolean("invert", false);
                curSymX = sc.optBoolean("symX", true);
                curSymY = sc.optBoolean("symY", false);
                curSymZ = sc.optBoolean("symZ", false);
                curRadialSym = sc.optInt("radial", 1);
                curDyntopo = sc.optBoolean("dyntopo", false);
                curUsePressure = sc.optBoolean("pressure", true);
                curPalmReject = sc.optBoolean("palm", true);
                curRemeshRes = sc.optInt("remeshRes", 20);
                glView.setPalmReject(curPalmReject);
                if (sculptStatsBadge != null) {
                    sculptStatsBadge.setText(String.format(Locale.US,
                            "ΔU:%d  ΔR:%d  Mask:%d  Set:#%d",
                            sc.optInt("undo", 0), sc.optInt("redo", 0),
                            sc.optInt("maskCnt", 0), sc.optInt("faceSet", 1)));
                }
            }

            updatingSliders = true;
            if (propCheckBox != null) propCheckBox.setChecked(curPropEnabled);
            if (propRadiusBar != null) {
                propRadiusBar.setProgress(Math.max(0, Math.min(50, Math.round((curPropRadius - 0.2f) * 10f))));
            }
            for (int i = 0; i < 4; i++) {
                if (falloffBtns[i] != null) highlightChip(falloffBtns[i], i == curPropFalloff);
            }
            if (curveBevelBar != null) {
                curveBevelBar.setProgress(Math.max(0, Math.min(50, Math.round((curCurveBevel - 0.02f) * 100f))));
            }
            if (curveResBar != null) {
                curveResBar.setProgress(Math.max(0, Math.min(60, curCurveRes - 6)));
            }
            if (curveClosedBox != null) curveClosedBox.setChecked(curCurveClosed);
            for (int i = 0; i < brushBtns.length; i++) {
                if (brushBtns[i] != null) highlightChip(brushBtns[i], i == curSculptBrush);
            }
            if (symBtns[0] != null) highlightChip(symBtns[0], curSymX);
            if (symBtns[1] != null) highlightChip(symBtns[1], curSymY);
            if (symBtns[2] != null) highlightChip(symBtns[2], curSymZ);
            if (symBtns[3] != null) {
                symBtns[3].setText(curRadialSym > 1 ? ("R" + curRadialSym) : "Rad");
                highlightChip(symBtns[3], curRadialSym > 1);
            }
            if (sculptRadiusBar != null) {
                sculptRadiusBar.setProgress(Math.max(0, Math.min(39, Math.round((curSculptRadius - 0.1f) * 10f))));
            }
            if (sculptStrengthBar != null) {
                sculptStrengthBar.setProgress(Math.max(2, Math.min(100, Math.round(curSculptStrength * 100f))));
            }
            if (sculptInvertBox != null) sculptInvertBox.setChecked(curSculptInvert);
            if (sculptDyntopoBox != null) sculptDyntopoBox.setChecked(curDyntopo);
            if (sculptPressureBox != null) sculptPressureBox.setChecked(curUsePressure);
            if (sculptPalmBox != null) sculptPalmBox.setChecked(curPalmReject);
            updatingSliders = false;

            if (rightDrawer.getVisibility() == View.VISIBLE && inObj) {
                JSONArray mods = s.optJSONArray("modifiers");
                String msig = mods != null ? mods.toString() : "[]";
                if (!msig.equals(lastModSignature)) {
                    lastModSignature = msig;
                    rebuildModifiersList(mods);
                }
            }

            // Live HUD pill (transform drag or measure readout)
            JSONObject msr = s.optJSONObject("measure");
            int msrCount = msr != null ? msr.optInt("count", 0) : 0;
            if (!dragLabel.isEmpty()) {
                hudPill.setText(dragLabel);
                hudPill.setVisibility(View.VISIBLE);
            } else if (msrCount >= 2 && msr != null) {
                double dist = msr.optDouble("dist", 0.0);
                if (msrCount == 2) {
                    hudPill.setText(String.format(Locale.US,
                            "Dist: %.3f  | Δ: %.2f, %.2f, %.2f  ×",
                            dist, msr.optDouble("dx"), msr.optDouble("dy"), msr.optDouble("dz")));
                } else {
                    double angle = msr.optDouble("angle", 0.0);
                    hudPill.setText(String.format(Locale.US,
                            "Total: %.3f  | ∠: %.1f°  ×", dist, angle));
                }
                hudPill.setVisibility(View.VISIBLE);
            } else {
                hudPill.setVisibility(View.GONE);
            }

            if (status.startsWith("GL Error:") && !status.equals(lastShownGlError)) {
                lastShownGlError = status;
                showErrorDialog("OpenGL ES Error", status);
            }

            for (int i = 0; i < shadingBtns.length; i++) highlightChip(shadingBtns[i], i == curShading);
            for (int i = 0; i < toolBtns.length; i++) highlightChip(toolBtns[i], i == tool);

            int[] axisColors = {COL_TEXT, COL_RED, COL_GREEN, COL_BLUE};
            for (int i = 0; i < 4; i++) {
                if (i == axis) {
                    axisBtns[i].setBackground(roundBox(i == 0 ? 0xFF4A505C : axisColors[i], dp(6), 0xFFFFFFFF));
                    axisBtns[i].setTextColor(i == 0 ? Color.WHITE : 0xFF141518);
                } else {
                    axisBtns[i].setBackground(roundBox(COL_BTN, dp(6), 0x33FFFFFF));
                    axisBtns[i].setTextColor(axisColors[i]);
                }
            }

            orthoBtn.setText(ortho ? Strings.ortho() : Strings.persp());
            highlightChip(orthoBtn, ortho);
            upAxisBtn.setText(curUpAxis == 1 ? "Z-Up" : "Y-Up");
            highlightChip(upAxisBtn, curUpAxis == 1);
            gridBtn.setText(Strings.grid() + (grid ? " ✓" : " ✕"));
            highlightChip(gridBtn, grid);
            highlightChip(snapBtn, curSnapEnabled);
            if (topBarLayout != 1) {
                spaceBtn.setText(curSpace == 1 ? Strings.localSpace() : Strings.worldSpace());
                highlightChip(spaceBtn, curSpace == 1);
            } else {
                spaceBtn.setBackground(roundBox(
                        curSpace == 1 ? 0xFF00838F : COL_BTN, dp(6),
                        curSpace == 1 ? 0xFF4DD0E1 : 0x33FFFFFF));
            }
            highlightChip(multiBtn, curMultiSelect);
            undoBtn.setAlpha(canUndo ? 1.0f : 0.42f);
            redoBtn.setAlpha(canRedo ? 1.0f : 0.42f);

            JSONArray pos = s.optJSONArray("pos");
            JSONArray rot = s.optJSONArray("rot");
            JSONArray scale = s.optJSONArray("scale");
            if (pos != null && rot != null && scale != null) {
                curPos = new float[]{(float) pos.optDouble(0), (float) pos.optDouble(1), (float) pos.optDouble(2)};
                curRotDeg = new float[]{(float) rot.optDouble(0), (float) rot.optDouble(1), (float) rot.optDouble(2)};
                curScale = new float[]{(float) scale.optDouble(0), (float) scale.optDouble(1), (float) scale.optDouble(2)};
            }

            if (rightDrawer.getVisibility() == View.VISIBLE) {
                int instCnt = s.optInt("activeInstCount", 0);
                String instTag = instCnt > 1 ? String.format(Locale.US, "  [x%d]", instCnt) : "";
                transformReadout.setText(String.format(Locale.US,
                        "Loc: %.2f  %.2f  %.2f\nRot: %.1f°  %.1f°  %.1f°\nScl: %.2f  %.2f  %.2f%s",
                        curPos[0], curPos[1], curPos[2],
                        curRotDeg[0], curRotDeg[1], curRotDeg[2],
                        curScale[0], curScale[1], curScale[2], instTag));

                JSONArray col = s.optJSONArray("color");
                if (col != null && col.length() >= 3) {
                    curColor = new float[]{(float) col.optDouble(0), (float) col.optDouble(1), (float) col.optDouble(2)};
                }
                curMetallic = (float) s.optDouble("metallic", 0.1);
                curRoughness = (float) s.optDouble("roughness", 0.45);
                updatingSliders = true;
                metallicBar.setProgress((int) (curMetallic * 100));
                roughnessBar.setProgress((int) (curRoughness * 100));
                updatingSliders = false;

                int selId = s.optInt("selId", -1);
                String sig = selId + "|" + outlinerFilter + "|" + searchQuery + "|"
                        + s.optString("collections") + "|" + s.optString("objects");
                if (!sig.equals(lastOutlinerSignature)) {
                    lastOutlinerSignature = sig;
                    rebuildOutliner(s);
                }
            }
        } catch (Exception ignored) {
        }
    }

    private void rebuildOutliner(JSONObject s) {
        outlinerList.removeAllViews();
        try {
            int activeId = s.optInt("selId", -1);
            JSONArray cols = s.optJSONArray("collections");
            JSONArray objs = s.optJSONArray("objects");
            if (cols == null || objs == null) return;

            for (int ci = 0; ci < cols.length(); ci++) {
                JSONObject c = cols.getJSONObject(ci);
                int colId = c.optInt("id");
                String colName = c.optString("name");
                boolean colVis = c.optBoolean("vis", true);
                boolean colLock = c.optBoolean("lock", false);
                JSONArray cRgb = c.optJSONArray("col");
                int dotColor = COL_ORANGE;
                if (cRgb != null && cRgb.length() >= 3) {
                    dotColor = Color.rgb(
                            (int) (cRgb.optDouble(0) * 255),
                            (int) (cRgb.optDouble(1) * 255),
                            (int) (cRgb.optDouble(2) * 255)
                    );
                }

                outlinerList.addView(buildCollectionHeader(colId, colName, colVis, colLock, dotColor));

                for (int oi = 0; oi < objs.length(); oi++) {
                    JSONObject o = objs.getJSONObject(oi);
                    if (o.optInt("colId", 1) != colId) continue;

                    String oname = o.optString("name");
                    boolean vis = o.optBoolean("vis", true);
                    boolean sel = o.optBoolean("sel", false);
                    if (!searchQuery.isEmpty() && !oname.toLowerCase(Locale.ROOT).contains(searchQuery)) continue;
                    if (outlinerFilter == 1 && !vis) continue;
                    if (outlinerFilter == 2 && !sel) continue;

                    outlinerList.addView(buildOutlinerRow(
                            o.optInt("id"),
                            oname,
                            vis,
                            o.optBoolean("lock", false),
                            o.optInt("depth", 0),
                            o.optInt("tris", 0),
                            o.optInt("inst", 1),
                            sel,
                            o.optInt("id") == activeId
                    ));
                }
            }
        } catch (Exception ignored) {
        }
    }

    private View buildCollectionHeader(int colId, String name, boolean vis, boolean lock, int dotColor) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(5), dp(4), dp(5), dp(4));
        row.setBackground(roundBox(0xFF1B1E24, dp(5), 0x33FFFFFF));
        LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rlp.topMargin = dp(4);
        rlp.bottomMargin = dp(2);
        row.setLayoutParams(rlp);

        View dot = new View(this);
        dot.setBackground(roundBox(dotColor, dp(6), 0x88FFFFFF));
        LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(dp(11), dp(11));
        dlp.setMargins(dp(2), 0, dp(6), 0);
        dot.setOnClickListener(v -> runAndSync(() -> NativeBridge.cycleCollectionColor(colId)));
        row.addView(dot, dlp);

        TextView label = new TextView(this);
        label.setText(name);
        label.setTextColor(vis ? COL_TEXT : COL_MUTED);
        label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        label.setTypeface(Typeface.DEFAULT_BOLD);
        label.setSingleLine(true);
        label.setOnLongClickListener(v -> {
            showCollectionOptionsDialog(colId, name);
            return true;
        });
        row.addView(label, rowLp(1f));

        TextView moveBtn = new TextView(this);
        moveBtn.setText(Strings.moveSelHere());
        moveBtn.setTextColor(COL_CYAN);
        moveBtn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        moveBtn.setPadding(dp(4), dp(2), dp(4), dp(2));
        moveBtn.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.moveSelectedToCollection(colId)));
        row.addView(moveBtn);

        TextView lk = new TextView(this);
        lk.setText(lock ? "L" : "U");
        lk.setTextColor(lock ? COL_ORANGE : COL_MUTED);
        lk.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        lk.setPadding(dp(5), dp(2), dp(5), dp(2));
        lk.setOnClickListener(v -> runAndSync(() -> NativeBridge.toggleCollectionLock(colId)));
        row.addView(lk);

        TextView eye = new TextView(this);
        eye.setText(vis ? "ON" : "OFF");
        eye.setTextColor(vis ? COL_GREEN : COL_MUTED);
        eye.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        eye.setPadding(dp(4), dp(2), dp(3), dp(2));
        eye.setOnClickListener(v -> runAndSync(() -> NativeBridge.toggleCollectionVisibility(colId)));
        row.addView(eye);
        return row;
    }

    private View buildOutlinerRow(int id, String name, boolean visible, boolean locked,
                                  int depth, int tris, int instCount, boolean selected, boolean active) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(6 + Math.min(depth, 4) * 10), dp(4), dp(5), dp(4));
        int bg = active ? COL_ACTIVE_BG : (selected ? COL_SEC_BG : 0xFF2B2E34);
        int border = active ? COL_ORANGE : (selected ? 0xCCBF6A24 : 0x22FFFFFF);
        row.setBackground(roundBox(bg, dp(6), border));
        LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rlp.bottomMargin = dp(2);
        row.setLayoutParams(rlp);

        String prefix = depth > 0 ? "└ " : "";
        String instBadge = instCount > 1 ? String.format(Locale.US, " [x%d]", instCount) : "";
        TextView label = new TextView(this);
        label.setText(String.format(Locale.US, "%s%s%s (%dt)", prefix, name, instBadge, tris));
        label.setTextColor(active ? COL_ORANGE : (selected ? 0xFFFFC078 : (visible ? COL_TEXT : COL_MUTED)));
        label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        label.setSingleLine(true);
        label.setOnClickListener(v -> runAndSync(() -> {
            if (curMultiSelect) {
                NativeBridge.toggleSelectObject(id);
            } else {
                NativeBridge.selectObject(id);
            }
        }));
        label.setOnLongClickListener(v -> {
            showRenameObjectDialog(id, name);
            return true;
        });
        row.addView(label, rowLp(1f));

        TextView ren = new TextView(this);
        ren.setText("✎");
        ren.setTextColor(COL_MUTED);
        ren.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        ren.setPadding(dp(4), dp(1), dp(4), dp(1));
        ren.setOnClickListener(v -> showRenameObjectDialog(id, name));
        row.addView(ren);

        TextView lk = new TextView(this);
        lk.setText(locked ? "L" : "U");
        lk.setTextColor(locked ? COL_ORANGE : COL_MUTED);
        lk.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        lk.setPadding(dp(4), dp(1), dp(4), dp(1));
        lk.setOnClickListener(v -> runAndSync(() -> NativeBridge.toggleLock(id)));
        row.addView(lk);

        TextView eye = new TextView(this);
        eye.setText(visible ? "ON" : "OFF");
        eye.setTextColor(visible ? COL_GREEN : COL_MUTED);
        eye.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        eye.setPadding(dp(4), dp(1), dp(2), dp(1));
        eye.setOnClickListener(v -> runAndSync(() -> NativeBridge.toggleVisibility(id)));
        row.addView(eye);
        return row;
    }

    // --- Dialogs ---

    private void showTransformDialog() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        root.setPadding(dp(16), dp(12), dp(16), dp(8));

        EditText[][] fields = new EditText[3][3];
        String[] rowLabels = {"Loc", "Rot°", "Scl"};
        float[][] vals = {curPos, curRotDeg, curScale};
        int[] axisCols = {COL_RED, COL_GREEN, COL_BLUE};
        String[] ax = {"X", "Y", "Z"};

        for (int r = 0; r < 3; r++) {
            TextView hdr = new TextView(this);
            hdr.setText(rowLabels[r]);
            hdr.setTextColor(COL_ORANGE);
            hdr.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
            hdr.setTypeface(Typeface.DEFAULT_BOLD);
            root.addView(hdr);

            LinearLayout line = new LinearLayout(this);
            line.setOrientation(LinearLayout.HORIZONTAL);
            for (int c = 0; c < 3; c++) {
                LinearLayout cell = new LinearLayout(this);
                cell.setOrientation(LinearLayout.VERTICAL);
                TextView lbl = new TextView(this);
                lbl.setText(ax[c]);
                lbl.setTextColor(axisCols[c]);
                lbl.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
                cell.addView(lbl);

                EditText et = new EditText(this);
                et.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED);
                et.setText(String.format(Locale.US, "%.2f", vals[r][c]));
                et.setSingleLine(true);
                et.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
                fields[r][c] = et;
                cell.addView(et);
                LinearLayout.LayoutParams clp = rowLp(1f);
                clp.setMargins(dp(2), 0, dp(2), dp(4));
                line.addView(cell, clp);
            }
            root.addView(line);
        }

        new AlertDialog.Builder(this)
                .setTitle(Strings.editXyz())
                .setView(root)
                .setPositiveButton(Strings.ok(), (d, w) -> {
                    try {
                        float px = parseFloat(fields[0][0], curPos[0]);
                        float py = parseFloat(fields[0][1], curPos[1]);
                        float pz = parseFloat(fields[0][2], curPos[2]);
                        float rx = parseFloat(fields[1][0], curRotDeg[0]);
                        float ry = parseFloat(fields[1][1], curRotDeg[1]);
                        float rz = parseFloat(fields[1][2], curRotDeg[2]);
                        float sx = parseFloat(fields[2][0], curScale[0]);
                        float sy = parseFloat(fields[2][1], curScale[1]);
                        float sz = parseFloat(fields[2][2], curScale[2]);
                        runResultAndSync(() -> NativeBridge.setTransformNumeric(px, py, pz, rx, ry, rz, sx, sy, sz));
                    } catch (Exception e) {
                        toast(String.valueOf(e.getMessage()));
                    }
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private LinearLayout buildUvEditorPanel() {
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(roundBox(0xEE1E2026, dp(10), COL_CYAN));
        panel.setPadding(dp(6), dp(6), dp(6), dp(6));

        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(this);
        title.setText("UV EDITOR (2D)");
        title.setTextColor(COL_CYAN);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        hdr.addView(title, rowLp(1f));
        hdr.addView(miniBtn("⟳", COL_ORANGE, v -> {
            runResultAndSync(() -> NativeBridge.uvTransform(0f, 0f, 45f, 1.0f));
            refreshUvEditor();
        }));
        hdr.addView(miniBtn("+", COL_TEXT, v -> {
            runResultAndSync(() -> NativeBridge.uvTransform(0f, 0f, 0f, 1.15f));
            refreshUvEditor();
        }));
        hdr.addView(miniBtn("−", COL_TEXT, v -> {
            runResultAndSync(() -> NativeBridge.uvTransform(0f, 0f, 0f, 0.85f));
            refreshUvEditor();
        }));
        hdr.addView(miniBtn("✕", COL_RED, v -> {
            uvOverlayPanel.setVisibility(View.GONE);
            highlightChip(uvToggleBtn, false);
        }));
        panel.addView(hdr);

        uvEditorView = new UvEditorView(this);
        panel.addView(uvEditorView, new LinearLayout.LayoutParams(dp(208), dp(208)));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        TextView smart = chipButton("Smart", 0xFF283A47, COL_TEXT);
        smart.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        smart.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.uvUnwrap(4));
            refreshUvEditor();
        });
        TextView pack = chipButton(Strings.uvPack(), 0xFF2C3440, COL_TEXT);
        pack.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        pack.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.uvPack(0.025f));
            refreshUvEditor();
        });
        row.addView(smart, rowLp(1f));
        row.addView(pack, rowLp(1f));
        panel.addView(row);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.BOTTOM | Gravity.START;
        lp.leftMargin = dp(60);
        lp.bottomMargin = dp(42);
        panel.setLayoutParams(lp);
        return panel;
    }

    private void refreshUvEditor() {
        if (glView == null || uvEditorView == null) return;
        glView.queueEvent(() -> {
            final String json = NativeBridge.getUvLayoutJson();
            runOnUiThread(() -> uvEditorView.setUvJson(json));
        });
    }

    private void pushPaintSettings() {
        final float r = curPaintColor[0], g = curPaintColor[1], b = curPaintColor[2];
        final float rad = curPaintRadius, str = curPaintStrength;
        final int bl = curPaintBlend, al = curPaintAlpha, tl = curPaintTool;
        final boolean sx = curPaintSymX, sy = curPaintSymY, sz = curPaintSymZ, pr = curPaintPressure;
        glView.queueRenderAction(() ->
                NativeBridge.setPaintSettings(r, g, b, rad, str, bl, al, tl, sx, sy, sz, pr));
    }

    private TextView miniChip(String label, int bgColor, int textColor) {
        TextView tv = chipButton(label, bgColor, textColor);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.6f);
        tv.setPadding(dp(4), dp(4), dp(4), dp(4));
        return tv;
    }

    private LinearLayout buildShaderGraphPanel() {
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(roundBox(0xEE181B22, dp(10), 0xFF5A482A));
        panel.setPadding(dp(6), dp(6), dp(6), dp(6));

        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(this);
        title.setText("SHADER NODES (GLSL Cache)");
        title.setTextColor(0xFFF5A623);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        hdr.addView(title, rowLp(1f));
        TextView glslBtn = miniChip("GLSL", 0xFF284A58, COL_CYAN);
        LinearLayout.LayoutParams gblp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        gblp.rightMargin = dp(4);
        glslBtn.setLayoutParams(gblp);
        glslBtn.setOnClickListener(v -> showCompiledGlslDialog());
        hdr.addView(glslBtn);
        TextView close = miniChip("X", 0xFF5A2A2A, Color.WHITE);
        close.setOnClickListener(v -> {
            shaderOverlayPanel.setVisibility(View.GONE);
            highlightChip(shdToggleBtn, false);
        });
        hdr.addView(close);
        panel.addView(hdr);

        shaderGraphView = new ShaderGraphView(this);
        LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(dp(290), dp(165));
        glp.topMargin = dp(4);
        glp.bottomMargin = dp(4);
        panel.addView(shaderGraphView, glp);

        panel.addView(buttonGrid(Strings.shaderPresets(), 3, idx -> {
            curShaderPreset = idx;
            runResultAndSync(() -> NativeBridge.setShaderGraphPreset(idx));
            refreshShaderGraph();
        }, 0xFF3E3122));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.leftMargin = dp(60);
        lp.topMargin = dp(58);
        panel.setLayoutParams(lp);
        return panel;
    }

    private void refreshShaderGraph() {
        if (glView == null || shaderGraphView == null) return;
        glView.queueEvent(() -> {
            final String json = NativeBridge.getShaderGraphJson();
            runOnUiThread(() -> shaderGraphView.setGraphJson(json));
        });
    }

    private void showCompiledGlslDialog() {
        glView.queueEvent(() -> {
            final String glsl = NativeBridge.getShaderGraphGlsl();
            runOnUiThread(() -> {
                ScrollView sv = new ScrollView(this);
                TextView tv = new TextView(this);
                tv.setText(glsl);
                tv.setTypeface(Typeface.MONOSPACE);
                tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
                tv.setTextColor(0xFFD6E4F0);
                tv.setTextIsSelectable(true);
                tv.setPadding(dp(10), dp(10), dp(10), dp(10));
                sv.addView(tv);
                new AlertDialog.Builder(this)
                        .setTitle(Strings.t("Compiled GLSL ES 3.0 (v3.6.0)", "كود GLSL ES 3.0 المجمّع (v3.6.0)"))
                        .setView(sv)
                        .setPositiveButton(Strings.close(), null)
                        .show();
            });
        });
    }

    private LinearLayout buildGraphEditorPanel() {
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(roundBox(0xEE14181E, dp(10), 0xFF3E6A52));
        panel.setPadding(dp(6), dp(6), dp(6), dp(6));

        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(this);
        title.setText("GRAPH EDITOR (Curves)");
        title.setTextColor(0xFF7CE8A8);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        hdr.addView(title, rowLp(1f));
        TextView close = miniChip("X", 0xFF5A2A2A, Color.WHITE);
        close.setOnClickListener(v -> {
            graphOverlayPanel.setVisibility(View.GONE);
            highlightChip(graphToggleBtn, false);
        });
        hdr.addView(close);
        panel.addView(hdr);

        graphEditorView = new GraphEditorView(this);
        LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(dp(300), dp(150));
        glp.topMargin = dp(4);
        glp.bottomMargin = dp(4);
        panel.addView(graphEditorView, glp);

        panel.addView(buttonGrid(Strings.interpNames(), 4, idx -> {
            curAnimInterp = idx;
            runResultAndSync(() -> NativeBridge.animSetInterp(idx));
            refreshGraphEditor();
        }, 0xFF243B2E));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.BOTTOM | Gravity.START;
        lp.leftMargin = dp(60);
        lp.bottomMargin = dp(86);
        panel.setLayoutParams(lp);
        return panel;
    }

    private void refreshGraphEditor() {
        if (glView == null || graphEditorView == null) return;
        glView.queueEvent(() -> {
            final String json = NativeBridge.getGraphJson();
            runOnUiThread(() -> graphEditorView.setGraphJson(json));
        });
    }

    private void runPathTraceDialog(final boolean transparentBg) {
        String[] presets = {
                Strings.t("Draft (256x192 · 4 spp)", "مسودة سريعة (256×192 · 4 spp)"),
                Strings.t("Preview (384x288 · 8 spp)", "معاينة متوازنة (384×288 · 8 spp)"),
                Strings.t("Final (512x384 · 16 spp)", "جودة نهائية (512×384 · 16 spp)")
        };
        final int[] ws = {256, 384, 512};
        final int[] hs = {192, 288, 384};
        final int[] spps = {4, 8, 16};
        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Path Tracer Quality (v3.7.0)", "جودة متتبع المسار (v3.7.0)"))
                .setItems(presets, (d, idx) -> startPathTraceRender(ws[idx], hs[idx], spps[idx], transparentBg))
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void startPathTraceRender(final int w, final int h, final int spp, final boolean transparentBg) {
        toast("Path Tracing " + w + "x" + h + " · " + spp + " spp...");
        new Thread(() -> {
            final byte[] png = NativeBridge.renderPathTracePng(w, h, spp, transparentBg);
            runOnUiThread(() -> {
                if (png == null || png.length < 24) {
                    showErrorDialog("Path Tracer", "Render returned empty image.");
                    return;
                }
                final android.graphics.Bitmap rawBmp = android.graphics.BitmapFactory.decodeByteArray(png, 0, png.length);
                final android.graphics.Bitmap[] current = {rawBmp};
                LinearLayout box = new LinearLayout(this);
                box.setOrientation(LinearLayout.VERTICAL);
                box.setPadding(dp(10), dp(6), dp(10), dp(6));

                final android.widget.ImageView iv = new android.widget.ImageView(this);
                iv.setAdjustViewBounds(true);
                iv.setImageBitmap(rawBmp);
                box.addView(iv);

                final TextView dnLbl = smallLabel(Strings.t("Denoise: 0%", "تنعيم الضوضاء: 0%"));
                final SeekBar dnBar = new SeekBar(this);
                dnBar.setMax(100);
                final TextView shLbl = smallLabel(Strings.t("Sharpen: 0%", "حدة وتوضيح: 0%"));
                final SeekBar shBar = new SeekBar(this);
                shBar.setMax(100);

                final Runnable applyLive = () -> {
                    float dn = dnBar.getProgress() / 100f;
                    float sh = shBar.getProgress() / 100f;
                    dnLbl.setText(Strings.t("Denoise: " + dnBar.getProgress() + "%", "تنعيم الضوضاء: " + dnBar.getProgress() + "%"));
                    shLbl.setText(Strings.t("Sharpen: " + shBar.getProgress() + "%", "حدة وتوضيح: " + shBar.getProgress() + "%"));
                    if (dn <= 0.01f && sh <= 0.01f) {
                        current[0] = rawBmp;
                    } else {
                        current[0] = enhanceBitmapDenoiseSharpen(rawBmp, dn, sh * 2.0f);
                    }
                    iv.setImageBitmap(current[0]);
                };
                SeekBar.OnSeekBarChangeListener l = new SeekBar.OnSeekBarChangeListener() {
                    @Override public void onStartTrackingTouch(SeekBar s) {}
                    @Override public void onProgressChanged(SeekBar s, int p, boolean fromUser) {
                        if (fromUser) applyLive.run();
                    }
                    @Override public void onStopTrackingTouch(SeekBar s) {}
                };
                dnBar.setOnSeekBarChangeListener(l);
                shBar.setOnSeekBarChangeListener(l);
                box.addView(dnLbl);
                box.addView(dnBar);
                box.addView(shLbl);
                box.addView(shBar);

                new AlertDialog.Builder(this)
                        .setTitle("CPU Path Tracer (" + w + "x" + h + " · " + spp + " spp)")
                        .setView(box)
                        .setPositiveButton(Strings.t("Save / Share", "حفظ / مشاركة"), (d, which) -> {
                            java.io.ByteArrayOutputStream bos = new java.io.ByteArrayOutputStream();
                            current[0].compress(android.graphics.Bitmap.CompressFormat.PNG, 100, bos);
                            String name = (dnBar.getProgress() > 0 || shBar.getProgress() > 0)
                                    ? "pathtrace_enhanced.png" : "pathtrace.png";
                            showSaveOrShareDialog(name, "image/png", bos.toByteArray());
                        })
                        .setNegativeButton(Strings.close(), null)
                        .show();
            });
        }).start();
    }

    private void showDesktopBridgeDialog() {
        final EditText input = new EditText(this);
        input.setHint("192.168.1.50:8765");
        input.setText("192.168.1.50:8765");
        input.setSingleLine(true);
        new AlertDialog.Builder(this)
                .setTitle("Blender Desktop Bridge (Wi-Fi LAN)")
                .setMessage("Run tools/blender_desktop_bridge.py on your PC, then enter IP:port:")
                .setView(input)
                .setPositiveButton("Cycles PNG", (d, w) -> requestBridgeRenderAsync(input.getText().toString().trim()))
                .setNeutralButton("Send .glb", (d, w) -> sendBridgeAsync(input.getText().toString().trim(), false))
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private interface BytesSupplier {
        byte[] get();
    }

    private File ensureAppExportFolder() {
        File dir = getExternalFilesDir("Exports");
        if (dir == null) dir = new File(getFilesDir(), "Exports");
        if (!dir.exists()) dir.mkdirs();
        return dir;
    }

    private String saveBytesToPhoneStorage(String fileName, String mimeType, byte[] data) throws Exception {
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            android.content.ContentValues cv = new android.content.ContentValues();
            cv.put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, fileName);
            cv.put(android.provider.MediaStore.MediaColumns.MIME_TYPE, mimeType);
            cv.put(android.provider.MediaStore.MediaColumns.RELATIVE_PATH, android.os.Environment.DIRECTORY_DOWNLOADS + "/BlenderMobileRS");
            Uri uri = getContentResolver().insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, cv);
            if (uri != null) {
                try (java.io.OutputStream os = getContentResolver().openOutputStream(uri)) {
                    if (os != null) {
                        os.write(data);
                        return "Downloads/BlenderMobileRS/" + fileName;
                    }
                }
            }
        }
        File out = new File(ensureAppExportFolder(), fileName);
        try (FileOutputStream fos = new FileOutputStream(out)) {
            fos.write(data);
        }
        return out.getAbsolutePath();
    }

    private void showSaveOrShareDialog(final String fileName, final String mimeType, final byte[] data) {
        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Export Ready: ", "الملف جاهز: ") + fileName)
                .setMessage(Strings.t(
                        "Save directly to Downloads/BlenderMobileRS/ on your phone, or share via apps.",
                        "يمكنك الحفظ مباشرة في ذاكرة الهاتف (Downloads/BlenderMobileRS) أو المشاركة عبر التطبيقات."))
                .setPositiveButton(Strings.t("Save to Phone", "حفظ في الهاتف"), (d, w) -> {
                    try {
                        String path = saveBytesToPhoneStorage(fileName, mimeType, data);
                        toast(Strings.t("Saved: ", "تم الحفظ: ") + path);
                    } catch (Exception e) {
                        showErrorDialog("Save Error", e.getMessage());
                    }
                })
                .setNeutralButton(Strings.t("Share", "مشاركة"), (d, w) -> {
                    try {
                        File dir = new File(getCacheDir(), "shared_exports");
                        if (!dir.exists()) dir.mkdirs();
                        File out = new File(dir, fileName);
                        try (FileOutputStream fos = new FileOutputStream(out)) {
                            fos.write(data);
                        }
                        Uri uri = Uri.parse("content://" + ShareProvider.AUTHORITY + "/" + fileName);
                        Intent share = new Intent(Intent.ACTION_SEND);
                        share.setType(mimeType);
                        share.putExtra(Intent.EXTRA_STREAM, uri);
                        share.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                        startActivity(Intent.createChooser(share, "Share " + fileName));
                    } catch (Exception e) {
                        showErrorDialog("Share Error", e.getMessage());
                    }
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void shareGeneratedFile(final String fileName, final String mimeType, final BytesSupplier supplier) {
        toast("Generating " + fileName + "...");
        new Thread(() -> {
            final byte[] data = supplier.get();
            runOnUiThread(() -> {
                if (data == null || data.length == 0) {
                    showErrorDialog("Export", "Generated file was empty: " + fileName);
                    return;
                }
                showSaveOrShareDialog(fileName, mimeType, data);
            });
        }).start();
    }

    private void exportMp4VideoAsync() {
        toast("Encoding MP4 (MediaCodec H.264)...");
        new Thread(() -> {
            try {
                File dir = new File(getCacheDir(), "shared_exports");
                if (!dir.exists()) dir.mkdirs();
                File out = new File(dir, "animation.mp4");
                Mp4Exporter.encodeAnimationToMp4(out, 256, 192, Math.max(12, curAnimFps), 12, 2);
                final byte[] mp4Bytes = readAllBytes(out);
                runOnUiThread(() -> showSaveOrShareDialog("animation.mp4", "video/mp4", mp4Bytes));
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog("MP4 Export", String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private void requestBridgeRenderAsync(final String addr) {
        toast("Requesting Cycles Render from " + addr + "...");
        new Thread(() -> {
            final byte[] png = NativeBridge.bridgeRequestRender(addr);
            runOnUiThread(() -> {
                if (png == null || png.length < 24) {
                    showErrorDialog("Desktop Bridge", "No PNG returned. Run tools/blender_desktop_bridge.py with Blender on PATH.");
                    return;
                }
                android.graphics.Bitmap bmp = android.graphics.BitmapFactory.decodeByteArray(png, 0, png.length);
                android.widget.ImageView iv = new android.widget.ImageView(this);
                iv.setAdjustViewBounds(true);
                iv.setImageBitmap(bmp);
                new AlertDialog.Builder(this)
                        .setTitle("Cycles Render (Desktop Bridge)")
                        .setView(iv)
                        .setPositiveButton(Strings.close(), null)
                        .show();
            });
        }).start();
    }

    private void sendBridgeAsync(final String addr, final boolean asBrs) {
        new Thread(() -> {
            final String msg = NativeBridge.sendToDesktopBridge(addr, asBrs);
            runOnUiThread(() -> {
                if (msg != null && msg.startsWith("ERR:")) {
                    showErrorDialog("Desktop Bridge", msg.substring(4));
                } else {
                    toast(msg);
                }
            });
        }).start();
    }

    private LinearLayout buildTimelineBar() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackground(roundBox(0xD81B1E24, dp(8), COL_PANEL_BORDER));
        bar.setPadding(dp(6), dp(3), dp(6), dp(3));

        tlPlayBtn = miniChip("▶", 0xFF2D5944, Color.WHITE);
        tlPlayBtn.setOnClickListener(v -> {
            curAnimPlaying = !curAnimPlaying;
            final boolean p = curAnimPlaying;
            tlPlayBtn.setText(p ? "||" : "▶");
            glView.queueEvent(() -> NativeBridge.animSetPlaying(p));
            if (p) {
                lastAnimTickMs = android.os.SystemClock.uptimeMillis();
                animHandler.removeCallbacks(animTickRunnable);
                animHandler.postDelayed(animTickRunnable, 16L);
            } else {
                animHandler.removeCallbacks(animTickRunnable);
                syncState();
            }
        });
        bar.addView(tlPlayBtn);

        tlFrameLabel = new TextView(this);
        tlFrameLabel.setText("F1");
        tlFrameLabel.setTextColor(COL_ORANGE);
        tlFrameLabel.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f);
        tlFrameLabel.setTypeface(Typeface.DEFAULT_BOLD);
        tlFrameLabel.setPadding(dp(6), 0, dp(4), 0);
        bar.addView(tlFrameLabel);

        tlScrubBar = new SeekBar(this);
        tlScrubBar.setMax(119);
        tlScrubBar.setProgress(0);
        tlScrubBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser || updatingSliders) return;
                final float fr = curAnimStart + p;
                curAnimFrame = fr;
                tlFrameLabel.setText(String.format("F%d", Math.round(fr)));
                glView.queueRenderAction(() -> NativeBridge.animSetFrame(fr));
                if (graphOverlayPanel != null && graphOverlayPanel.getVisibility() == View.VISIBLE) {
                    refreshGraphEditor();
                }
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) { syncState(); }
        });
        bar.addView(tlScrubBar, rowLp(1f));

        TextView keyBtn = miniChip("◆", 0xFF5A4218, 0xFFFFE599);
        keyBtn.setOnClickListener(v -> {
            runResultAndSync(() -> NativeBridge.insertKeyframe(3));
            refreshGraphEditor();
        });
        bar.addView(keyBtn);

        tlAutoBtn = miniChip(Strings.autoKey(), COL_BTN, 0xFFFF8080);
        tlAutoBtn.setOnClickListener(v -> {
            curAnimAuto = !curAnimAuto;
            highlightChip(tlAutoBtn, curAnimAuto);
            glView.queueEvent(() -> NativeBridge.animSetConfig(curAnimFps, curAnimStart, curAnimEnd, curAnimLoop, curAnimAuto));
        });
        bar.addView(tlAutoBtn);

        tlLoopBtn = miniChip(Strings.loopLbl(), COL_BTN, COL_TEXT);
        tlLoopBtn.setOnClickListener(v -> {
            curAnimLoop = !curAnimLoop;
            highlightChip(tlLoopBtn, curAnimLoop);
            glView.queueEvent(() -> NativeBridge.animSetConfig(curAnimFps, curAnimStart, curAnimEnd, curAnimLoop, curAnimAuto));
        });
        bar.addView(tlLoopBtn);

        tlFpsBtn = miniChip("24fps", COL_BTN, COL_CYAN);
        tlFpsBtn.setOnClickListener(v -> {
            curAnimFps = curAnimFps == 24 ? 30 : (curAnimFps == 30 ? 60 : 24);
            tlFpsBtn.setText(curAnimFps + "fps");
            glView.queueEvent(() -> NativeBridge.animSetConfig(curAnimFps, curAnimStart, curAnimEnd, curAnimLoop, curAnimAuto));
        });
        bar.addView(tlFpsBtn);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.BOTTOM;
        lp.leftMargin = dp(8);
        lp.rightMargin = dp(8);
        lp.bottomMargin = dp(38);
        bar.setLayoutParams(lp);
        return bar;
    }

    private void pushPbrSettings() {
        final float er = curPbrEm[0], eg = curPbrEm[1], eb = curPbrEm[2], es = curPbrEmStr;
        final float ao = curPbrAo, ns = curPbrNormStr, al = curPbrAlpha, co = curPbrCutoff, ps = curPbrProcScale;
        final int am = curPbrAlphaMode, pk = curPbrProc;
        final float r2 = curPbrC2[0], g2 = curPbrC2[1], b2 = curPbrC2[2];
        glView.queueRenderAction(() ->
                NativeBridge.setMaterialPbr(er, eg, eb, es, ao, ns, al, am, co, pk, ps, r2, g2, b2));
    }

    private void pushEnvSettings() {
        final int m = curEnvMode;
        final float el = curSunElev, az = curSunAzim, tb = curTurbidity, ex = curSkyExp;
        glView.queueRenderAction(() -> NativeBridge.setEnvSettings(m, el, az, tb, ex));
    }

    private void pushPostProcess() {
        final boolean sh = curShadowOn, ca = curCatcher, bl = curBloomOn, ss = curSsaoOn, fx = curFxaaOn;
        final int res = curShadowRes, tm = curToneMap;
        final float ex = curPpExp, bs = curBloomStr, sss = curSsaoStr, vg = curVig;
        glView.queueRenderAction(() ->
                NativeBridge.setPostProcess(sh, res, ca, tm, ex, bl, bs, ss, sss, vg, fx, 1f, 1f, 1f));
    }

    private void launchImagePicker(int reqCode) {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("image/*");
        startActivityForResult(i, reqCode);
    }

    private void launchHdrPicker() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("*/*");
        startActivityForResult(i, REQ_IMPORT_HDR);
    }

    private void pushSculptSettings() {
        final float r = curSculptRadius, st = curSculptStrength;
        final boolean inv = curSculptInvert, sx = curSymX, sy = curSymY, sz = curSymZ;
        final int rad = curRadialSym;
        final boolean dyn = curDyntopo, pres = curUsePressure, palm = curPalmReject;
        glView.queueRenderAction(() ->
                NativeBridge.setSculptSettings(r, st, inv, sx, sy, sz, rad, dyn, pres, palm));
    }

    private void rebuildModifiersList(JSONArray mods) {
        if (modifiersList == null) return;
        modifiersList.removeAllViews();
        if (mods == null || mods.length() == 0) return;

        for (int i = 0; i < mods.length(); i++) {
            JSONObject m = mods.optJSONObject(i);
            if (m == null) continue;
            final int id = m.optInt("id");
            final String name = m.optString("name", "Mod");
            final String sum = m.optString("sum", "");
            final boolean enabled = m.optBoolean("enabled", true);

            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(dp(4), dp(3), dp(4), dp(3));
            row.setBackground(roundBox(enabled ? 0xFF282E38 : 0xFF202226, dp(6), 0x44FFFFFF));
            LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            rlp.setMargins(0, dp(2), 0, dp(2));
            row.setLayoutParams(rlp);

            TextView title = new TextView(this);
            title.setText(name + " · " + sum);
            title.setTextColor(enabled ? COL_TEXT : COL_MUTED);
            title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.2f);
            title.setSingleLine(true);
            final JSONObject modCopy = m;
            title.setOnClickListener(v -> showEditModifierDialog(modCopy));
            row.addView(title, rowLp(1f));

            row.addView(miniBtn("▲", COL_TEXT, v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 1))));
            row.addView(miniBtn("▼", COL_TEXT, v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 2))));
            row.addView(miniBtn(enabled ? "●" : "○", enabled ? COL_GREEN : COL_MUTED,
                    v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 0))));
            row.addView(miniBtn("⧉", COL_CYAN, v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 3))));
            row.addView(miniBtn("✓", COL_ORANGE, v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 5))));
            row.addView(miniBtn("✕", COL_RED, v -> runResultAndSync(() -> NativeBridge.modifierAction(id, 4))));
            modifiersList.addView(row);
        }
    }

    private TextView miniBtn(String label, int color, View.OnClickListener click) {
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextColor(color);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        tv.setPadding(dp(4), dp(2), dp(4), dp(2));
        tv.setOnClickListener(click);
        return tv;
    }

    private void showEditModifierDialog(JSONObject m) {
        final int id = m.optInt("id");
        final String name = m.optString("name", "Modifier");
        final float p1 = (float) m.optDouble("p1", 0.0);
        final float p2 = (float) m.optDouble("p2", 0.0);
        final int cnt = m.optInt("cnt", 1);
        final int sub = m.optInt("sub", 0);
        final int flags = m.optInt("flags", 0);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        root.setPadding(dp(16), dp(12), dp(16), dp(8));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        EditText p1Et = makeNumField(String.format(Locale.US, "%.3f", p1));
        EditText p2Et = makeNumField(String.format(Locale.US, "%.3f", p2));
        EditText cntEt = makeNumField(String.valueOf(cnt));
        row.addView(labeledCell("Param 1", p1Et), rowLp(1f));
        row.addView(labeledCell("Param 2", p2Et), rowLp(1f));
        row.addView(labeledCell("Count/Lvl", cntEt), rowLp(1f));
        root.addView(row);

        LinearLayout row2 = new LinearLayout(this);
        row2.setOrientation(LinearLayout.HORIZONTAL);
        EditText subEt = makeNumField(String.valueOf(sub));
        EditText flgEt = makeNumField(String.valueOf(flags));
        row2.addView(labeledCell("SubMode", subEt), rowLp(1f));
        row2.addView(labeledCell("AxisFlags", flgEt), rowLp(1f));
        root.addView(row2);

        new AlertDialog.Builder(this)
                .setTitle(name)
                .setView(root)
                .setPositiveButton(Strings.apply(), (d, w) -> {
                    final float np1 = parseFloat(p1Et, p1);
                    final float np2 = parseFloat(p2Et, p2);
                    final int ncnt = Math.round(parseFloat(cntEt, cnt));
                    final int nsub = Math.round(parseFloat(subEt, sub));
                    final int nflg = Math.round(parseFloat(flgEt, flags));
                    runResultAndSync(() -> NativeBridge.updateModifier(id, np1, np2, ncnt, nsub, nflg));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void showText3dDialog() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        root.setPadding(dp(16), dp(12), dp(16), dp(8));

        EditText textEt = new EditText(this);
        textEt.setHint(Strings.text3dHint());
        textEt.setText("RS3D");
        textEt.setSingleLine(true);
        root.addView(textEt);

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        EditText sizeEt = makeNumField("0.80");
        EditText depthEt = makeNumField("0.22");
        EditText bevelEt = makeNumField("0.03");
        row.addView(labeledCell("Size", sizeEt), rowLp(1f));
        row.addView(labeledCell("Depth", depthEt), rowLp(1f));
        row.addView(labeledCell("Bevel", bevelEt), rowLp(1f));
        root.addView(row);

        new AlertDialog.Builder(this)
                .setTitle(Strings.text3dBtn())
                .setView(root)
                .setPositiveButton(Strings.apply(), (d, w) -> {
                    final String txt = textEt.getText().toString();
                    final float sz = parseFloat(sizeEt, 0.8f);
                    final float dpth = parseFloat(depthEt, 0.22f);
                    final float bev = parseFloat(bevelEt, 0.03f);
                    runResultAndSync(() -> NativeBridge.addText3d(txt, sz, dpth, bev));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void showSpinLatheDialog() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.HORIZONTAL);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        root.setPadding(dp(16), dp(12), dp(16), dp(8));

        EditText segEt = makeNumField("24");
        EditText angEt = makeNumField("360");
        root.addView(labeledCell("Segments", segEt), rowLp(1f));
        root.addView(labeledCell("Angle°", angEt), rowLp(1f));

        new AlertDialog.Builder(this)
                .setTitle(Strings.spinLatheBtn())
                .setView(root)
                .setPositiveButton(Strings.apply(), (d, w) -> {
                    final int segs = Math.round(parseFloat(segEt, 24f));
                    final float ang = parseFloat(angEt, 360f);
                    runResultAndSync(() -> NativeBridge.spinLathe(segs, ang));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private EditText makeNumField(String initial) {
        EditText et = new EditText(this);
        et.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED);
        et.setText(initial);
        et.setSingleLine(true);
        et.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        return et;
    }

    private LinearLayout labeledCell(String label, EditText et) {
        LinearLayout cell = new LinearLayout(this);
        cell.setOrientation(LinearLayout.VERTICAL);
        cell.setPadding(dp(3), dp(4), dp(3), 0);
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextColor(COL_ORANGE);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        cell.addView(tv);
        cell.addView(et);
        return cell;
    }

    private void showSnapDialog() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        root.setPadding(dp(16), dp(12), dp(16), dp(8));

        CheckBox cb = new CheckBox(this);
        cb.setText(Strings.snap());
        cb.setChecked(curSnapEnabled);
        root.addView(cb);

        EditText mv = numField(root, "Move Step", curSnapMove);
        EditText rt = numField(root, "Rotate Step (°)", curSnapRot);
        EditText sc = numField(root, "Scale Step", curSnapScale);

        new AlertDialog.Builder(this)
                .setTitle(Strings.snapSetup())
                .setView(root)
                .setPositiveButton(Strings.ok(), (d, w) -> {
                    final boolean en = cb.isChecked();
                    final float m = parseFloat(mv, 0.5f);
                    final float r = parseFloat(rt, 15f);
                    final float s = parseFloat(sc, 0.1f);
                    runAndSync(() -> NativeBridge.setSnapSettings(en, m, r, s));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private EditText numField(LinearLayout parent, String label, float value) {
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        parent.addView(tv);
        EditText et = new EditText(this);
        et.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL);
        et.setText(String.format(Locale.US, "%.2f", value));
        parent.addView(et);
        return et;
    }

    private float parseFloat(EditText et, float fallback) {
        try {
            return Float.parseFloat(et.getText().toString().trim());
        } catch (Exception e) {
            return fallback;
        }
    }

    private void showRenameObjectDialog(int id, String currentName) {
        EditText et = new EditText(this);
        et.setText(currentName);
        et.setSingleLine(true);
        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Rename Object", "إعادة تسمية الكائن"))
                .setView(et)
                .setPositiveButton(Strings.save(), (d, w) -> {
                    final String next = et.getText().toString();
                    runResultAndSync(() -> NativeBridge.renameObject(id, next));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void showAddCollectionDialog() {
        EditText et = new EditText(this);
        et.setHint(Strings.t("Collection name", "اسم المجموعة"));
        et.setSingleLine(true);
        new AlertDialog.Builder(this)
                .setTitle(Strings.addCollection())
                .setView(et)
                .setPositiveButton(Strings.ok(), (d, w) -> {
                    final String name = et.getText().toString();
                    runAndSync(() -> NativeBridge.addCollection(name));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void showCollectionOptionsDialog(int colId, String currentName) {
        EditText et = new EditText(this);
        et.setText(currentName);
        et.setSingleLine(true);
        AlertDialog.Builder b = new AlertDialog.Builder(this)
                .setTitle(currentName)
                .setView(et)
                .setPositiveButton(Strings.save(), (d, w) -> {
                    final String next = et.getText().toString();
                    runResultAndSync(() -> NativeBridge.renameCollection(colId, next));
                })
                .setNegativeButton(Strings.cancel(), null);
        if (colId != 1) {
            b.setNeutralButton(Strings.delete(), (d, w) ->
                    runResultAndSync(() -> NativeBridge.deleteCollection(colId)));
        }
        b.show();
    }

    // --- SAF File I/O ---

    private void launchSaveBrs() {
        glView.queueEvent(() -> {
            final byte[] data = NativeBridge.saveProjectBrs();
            runOnUiThread(() -> {
                pendingSaveBrs = data;
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("application/octet-stream");
                intent.putExtra(Intent.EXTRA_TITLE, "project.brs");
                startActivityForResult(intent, REQ_SAVE_BRS);
            });
        });
    }

    private void launchOpenBrs() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, REQ_OPEN_BRS);
    }

    private void launchImportPicker() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, REQ_IMPORT);
    }

    private void launchExportObj() {
        glView.queueEvent(() -> {
            final String obj = NativeBridge.exportObj();
            runOnUiThread(() -> {
                pendingExportObj = obj;
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("text/plain");
                intent.putExtra(Intent.EXTRA_TITLE, "blender_rs_scene.obj");
                startActivityForResult(intent, REQ_EXPORT_OBJ);
            });
        });
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        if (requestCode == REQ_IMPORT) {
            importFromUri(uri, false);
        } else if (requestCode == REQ_OPEN_BRS) {
            importFromUri(uri, true);
        } else if (requestCode == REQ_EXPORT_OBJ && pendingExportObj != null) {
            try (OutputStream os = getContentResolver().openOutputStream(uri)) {
                if (os != null) {
                    os.write(pendingExportObj.getBytes(StandardCharsets.UTF_8));
                    os.flush();
                    toast(Strings.t("Exported OBJ successfully", "تم تصدير ملف OBJ بنجاح"));
                }
            } catch (Exception e) {
                showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage()));
            } finally {
                pendingExportObj = null;
            }
        } else if (requestCode == REQ_SAVE_BRS && pendingSaveBrs != null) {
            try (OutputStream os = getContentResolver().openOutputStream(uri)) {
                if (os != null) {
                    os.write(pendingSaveBrs);
                    os.flush();
                    hasUnsavedChanges = false;
                    deleteAutosave();
                    toast(Strings.t("Saved .brs project", "تم حفظ المشروع .brs"));
                }
            } catch (Exception e) {
                showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage()));
            } finally {
                pendingSaveBrs = null;
            }
        } else if (requestCode == REQ_IMPORT_TEX || requestCode == REQ_IMPORT_NORM) {
            final int slot = (requestCode == REQ_IMPORT_NORM) ? 1 : 0;
            importTextureFromUri(uri, slot);
        } else if (requestCode == REQ_IMPORT_HDR) {
            importHdrFromUri(uri);
        } else if (requestCode == REQ_SAVE_ASSET && pendingExportAsset != null) {
            try (OutputStream os = getContentResolver().openOutputStream(uri)) {
                if (os != null) {
                    os.write(pendingExportAsset);
                    os.flush();
                    toast(Strings.t("Exported: ", "تم التصدير: ") + pendingExportName);
                }
            } catch (Exception e) {
                showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage()));
            } finally {
                pendingExportAsset = null;
            }
        } else if (requestCode == REQ_IMPORT_FOLDER) {
            importFromFolderTree(uri);
        } else if (requestCode == REQ_IMPORT_RIGGED_GLB) {
            importRiggedGlbFromUri(uri);
        }
    }

    private void launchRiggedGlbImport() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, REQ_IMPORT_RIGGED_GLB);
    }

    private void importRiggedGlbFromUri(Uri uri) {
        new Thread(() -> {
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is == null) throw new Exception("Unable to open stream");
                byte[] bytes = readAllBytes(is);
                glView.queueRenderAction(() -> {
                    final String res = NativeBridge.importRiggedGlb(bytes);
                    final String json = NativeBridge.getStateJson();
                    runOnUiThread(() -> {
                        if (res != null && res.startsWith("ERR:")) {
                            showErrorDialog(Strings.errTitle(), res.substring(4));
                        } else {
                            hasUnsavedChanges = true;
                            toast(res);
                        }
                        lastOutlinerSignature = "";
                        applyStateJson(json);
                    });
                });
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private static boolean glbHasSkins(byte[] b) {
        if (b == null || b.length < 28) return false;
        if (b[0] != 'g' || b[1] != 'l' || b[2] != 'T' || b[3] != 'F') return false;
        int jsonLen = (b[12] & 0xFF) | ((b[13] & 0xFF) << 8) | ((b[14] & 0xFF) << 16) | ((b[15] & 0xFF) << 24);
        if (jsonLen <= 0 || 20 + jsonLen > b.length) return false;
        String json = new String(b, 20, Math.min(jsonLen, 131072), StandardCharsets.UTF_8);
        return json.contains("\"skins\"");
    }

    private void showExportDialog() {
        String[] fmts = {"GLB (.glb)", "glTF 2.0 (.gltf)", "Wavefront (.obj)", "Material (.mtl)",
                "STL Binary (.stl)", "STL ASCII (.stl)", "PLY ASCII (.ply)", "3MF (.3mf)"};
        String[] exts = {"scene.glb", "scene.gltf", "scene.obj", "scene.mtl",
                "scene.stl", "scene.stl", "scene.ply", "scene.3mf"};
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(18), dp(10), dp(18), dp(6));

        Spinner fmtSpin = new Spinner(this);
        ArrayAdapter<String> fa = new ArrayAdapter<>(this, android.R.layout.simple_spinner_dropdown_item, fmts);
        fmtSpin.setAdapter(fa);
        box.addView(fmtSpin);

        String[] units = {"Meters (1.0)", "Centimeters (100x)", "Millimeters (1000x)", "Inches (39.37x)"};
        float[] uScales = {1.0f, 100.0f, 1000.0f, 39.3701f};
        Spinner unitSpin = new Spinner(this);
        unitSpin.setAdapter(new ArrayAdapter<>(this, android.R.layout.simple_spinner_dropdown_item, units));
        box.addView(unitSpin);

        CheckBox selBox = new CheckBox(this);
        selBox.setText(Strings.selectedOnly());
        box.addView(selBox);

        CheckBox modBox = new CheckBox(this);
        modBox.setText(Strings.applyMods());
        modBox.setChecked(true);
        box.addView(modBox);

        CheckBox zBox = new CheckBox(this);
        zBox.setText(Strings.zUpAxis());
        box.addView(zBox);

        new AlertDialog.Builder(this)
                .setTitle(Strings.exportDialogBtn())
                .setView(box)
                .setPositiveButton(Strings.exportSave(), (d, w) -> {
                    int fi = fmtSpin.getSelectedItemPosition();
                    pendingExportName = exts[fi];
                    exportAndShareOrSave(fi, selBox.isChecked(), modBox.isChecked(),
                            uScales[unitSpin.getSelectedItemPosition()], zBox.isChecked(), false);
                })
                .setNeutralButton(Strings.shareBtn(), (d, w) -> {
                    int fi = fmtSpin.getSelectedItemPosition();
                    pendingExportName = exts[fi];
                    exportAndShareOrSave(fi, selBox.isChecked(), modBox.isChecked(),
                            uScales[unitSpin.getSelectedItemPosition()], zBox.isChecked(), true);
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void exportAndShareOrSave(
            final int fmt, final boolean selOnly, final boolean applyMods,
            final float scaleUnit, final boolean zUp, final boolean share
    ) {
        String[] exts = {"scene.glb", "scene.gltf", "scene.obj", "scene.mtl",
                "scene.stl", "scene.stl", "scene.ply", "scene.3mf"};
        final String fileName = exts[Math.max(0, Math.min(exts.length - 1, fmt))];
        glView.queueEvent(() -> {
            byte[] raw = NativeBridge.exportAsset(fmt, selOnly, applyMods, scaleUnit, zUp);
            if (fmt == 7 && raw != null && raw.length > 0) {
                raw = wrap3mfZip(raw);
            }
            final byte[] data = raw;
            runOnUiThread(() -> {
                if (data == null || data.length == 0) {
                    showErrorDialog(Strings.errTitle(), "Nothing exported");
                    return;
                }
                if (share) {
                    shareExportedFile(fileName, data);
                } else {
                    pendingExportAsset = data;
                    pendingExportName = fileName;
                    Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                    i.addCategory(Intent.CATEGORY_OPENABLE);
                    i.setType("*/*");
                    i.putExtra(Intent.EXTRA_TITLE, fileName);
                    startActivityForResult(i, REQ_SAVE_ASSET);
                }
            });
        });
    }

    private byte[] wrap3mfZip(byte[] modelXml) {
        try {
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            ZipOutputStream zos = new ZipOutputStream(bos);
            String ct = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>";
            String rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
            zos.putNextEntry(new ZipEntry("[Content_Types].xml"));
            zos.write(ct.getBytes(StandardCharsets.UTF_8));
            zos.closeEntry();
            zos.putNextEntry(new ZipEntry("_rels/.rels"));
            zos.write(rels.getBytes(StandardCharsets.UTF_8));
            zos.closeEntry();
            zos.putNextEntry(new ZipEntry("3D/3dmodel.model"));
            zos.write(modelXml);
            zos.closeEntry();
            zos.finish();
            zos.close();
            return bos.toByteArray();
        } catch (Exception e) {
            return modelXml;
        }
    }

    private void shareExportedFile(String fileName, byte[] data) {
        try {
            File dir = new File(getCacheDir(), "shared");
            if (!dir.exists()) dir.mkdirs();
            File f = new File(dir, fileName);
            try (FileOutputStream fos = new FileOutputStream(f)) {
                fos.write(data);
            }
            Uri uri = Uri.parse("content://" + ShareProvider.AUTHORITY + "/" + fileName);
            Intent send = new Intent(Intent.ACTION_SEND);
            send.setType("*/*");
            send.putExtra(Intent.EXTRA_STREAM, uri);
            send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivity(Intent.createChooser(send, Strings.shareBtn()));
        } catch (Exception e) {
            showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage()));
        }
    }

    private void showPrintCheckDialog() {
        glView.queueEvent(() -> {
            final String json = NativeBridge.inspectPrint3d(1.0f);
            runOnUiThread(() -> {
                try {
                    JSONObject o = new JSONObject(json);
                    if (o.has("err")) {
                        showErrorDialog(Strings.errTitle(), o.getString("err"));
                        return;
                    }
                    JSONArray sz = o.optJSONArray("sizeCm");
                    String dims = sz != null && sz.length() == 3
                            ? String.format(Locale.US, "%.1f × %.1f × %.1f cm", sz.optDouble(0), sz.optDouble(1), sz.optDouble(2))
                            : "-";
                    String msg = String.format(Locale.US,
                            "Volume: %.2f cm³\nSurface Area: %.2f cm²\nSize: %s\nTriangles: %d\n\nOpen Holes: %d\nNon-Manifold Edges: %d\nMin Thickness: %.2f mm\nWatertight: %s",
                            o.optDouble("volumeCm3", 0.0),
                            o.optDouble("areaCm2", 0.0),
                            dims,
                            o.optInt("tris", 0),
                            o.optInt("holes", 0),
                            o.optInt("nonManifold", 0),
                            o.optDouble("minThickMm", 0.0),
                            o.optBoolean("watertight", false) ? "YES (Ready to Print)" : "NO (Repair Needed)");
                    new AlertDialog.Builder(this)
                            .setTitle(Strings.printCheckBtn())
                            .setMessage(msg)
                            .setPositiveButton("OK", null)
                            .show();
                } catch (Exception e) {
                    showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage()));
                }
            });
        });
    }

    private void launchFolderImport() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        startActivityForResult(i, REQ_IMPORT_FOLDER);
    }

    private void importFromFolderTree(Uri treeUri) {
        new Thread(() -> {
            try {
                String docId = DocumentsContract.getTreeDocumentId(treeUri);
                Uri childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId);
                String mainName = null;
                byte[] mainBytes = null;
                ByteArrayOutputStream packed = new ByteArrayOutputStream();
                int extraCount = 0;
                try (Cursor c = getContentResolver().query(childrenUri,
                        new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME},
                        null, null, null)) {
                    if (c != null) {
                        while (c.moveToNext()) {
                            String cid = c.getString(0);
                            String cname = c.getString(1);
                            if (cname == null) continue;
                            Uri fileUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, cid);
                            byte[] fb;
                            try (InputStream is = getContentResolver().openInputStream(fileUri)) {
                                if (is == null) continue;
                                fb = readAllBytes(is);
                            }
                            String low = cname.toLowerCase(Locale.ROOT);
                            if (low.endsWith(".gltf") && mainBytes == null) {
                                mainName = cname;
                                mainBytes = fb;
                            } else {
                                byte[] nb = cname.getBytes(StandardCharsets.UTF_8);
                                packed.write(leInt(nb.length));
                                packed.write(nb);
                                packed.write(leInt(fb.length));
                                packed.write(fb);
                                extraCount++;
                            }
                        }
                    }
                }
                if (mainBytes == null) throw new Exception("No .gltf file found in folder");
                ByteArrayOutputStream bundle = new ByteArrayOutputStream();
                bundle.write(leInt(extraCount));
                bundle.write(packed.toByteArray());
                final String mn = mainName;
                final byte[] mb = mainBytes;
                final byte[] pk = bundle.toByteArray();
                runResultAndSync(() -> NativeBridge.importGltfBundle(mn, mb, pk));
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private byte[] leInt(int v) {
        return ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(v).array();
    }

    private void importTextureFromUri(Uri uri, final int slot) {
        new Thread(() -> {
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is == null) throw new Exception("Unable to open image stream");
                Bitmap raw = BitmapFactory.decodeStream(is);
                if (raw == null) throw new Exception("Unsupported image format");
                Bitmap bmp = raw.getConfig() == Bitmap.Config.ARGB_8888 ? raw : raw.copy(Bitmap.Config.ARGB_8888, false);
                if (bmp != raw) raw.recycle();
                final int w = bmp.getWidth();
                final int h = bmp.getHeight();
                ByteBuffer buf = ByteBuffer.allocate(w * h * 4);
                bmp.copyPixelsToBuffer(buf);
                bmp.recycle();
                final byte[] rgba = buf.array();
                runResultAndSync(() -> NativeBridge.loadImageTexture(slot, w, h, rgba));
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private void importHdrFromUri(Uri uri) {
        new Thread(() -> {
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is == null) throw new Exception("Unable to open HDR stream");
                final byte[] bytes = readAllBytes(is);
                runResultAndSync(() -> NativeBridge.loadHdrEnv(bytes));
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private byte[] readAllBytes(InputStream is) throws Exception {
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        byte[] buf = new byte[16384];
        int n;
        while ((n = is.read(buf)) >= 0) {
            bos.write(buf, 0, n);
            if (bos.size() > 64 * 1024 * 1024) {
                throw new Exception("File too large (>64 MB)");
            }
        }
        return bos.toByteArray();
    }

    private void importFromUri(Uri uri, boolean forceBrs) {
        final String fileName = resolveFileName(uri);
        new Thread(() -> {
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is == null) throw new Exception("Unable to open stream");
                final byte[] bytes = readAllBytes(is);
                final String low = fileName.toLowerCase(Locale.ROOT);
                // Handle ZIP archives (.zip glTF bundles and zipped .3mf packages)
                if (!forceBrs && (low.endsWith(".zip") || low.endsWith(".3mf")) && bytes.length >= 4 && bytes[0] == 'P' && bytes[1] == 'K') {
                    String mainName = null;
                    byte[] mainBytes = null;
                    ByteArrayOutputStream packed = new ByteArrayOutputStream();
                    int extraCount = 0;
                    try (ZipInputStream zis = new ZipInputStream(new ByteArrayInputStream(bytes))) {
                        ZipEntry ze;
                        while ((ze = zis.getNextEntry()) != null) {
                            if (ze.isDirectory()) continue;
                            String en = ze.getName();
                            String el = en.toLowerCase(Locale.ROOT);
                            byte[] eb = readAllBytes(zis);
                            if (low.endsWith(".3mf") && el.endsWith(".model")) {
                                final byte[] modelBytes = eb;
                                runResultAndSync(() -> NativeBridge.importFile(en, modelBytes));
                                return;
                            }
                            if ((el.endsWith(".gltf") || el.endsWith(".glb")) && mainBytes == null) {
                                mainName = en;
                                mainBytes = eb;
                            } else {
                                byte[] nb = en.getBytes(StandardCharsets.UTF_8);
                                packed.write(leInt(nb.length));
                                packed.write(nb);
                                packed.write(leInt(eb.length));
                                packed.write(eb);
                                extraCount++;
                            }
                        }
                    }
                    if (mainBytes != null) {
                        ByteArrayOutputStream bundle = new ByteArrayOutputStream();
                        bundle.write(leInt(extraCount));
                        bundle.write(packed.toByteArray());
                        final String mn = mainName;
                        final byte[] mb = mainBytes;
                        final byte[] pk = bundle.toByteArray();
                        runResultAndSync(() -> NativeBridge.importGltfBundle(mn, mb, pk));
                        return;
                    }
                    throw new Exception("No supported 3D model found inside archive");
                }
                glView.queueRenderAction(() -> {
                    final boolean isRiggedGlb = !forceBrs && low.endsWith(".glb") && glbHasSkins(bytes);
                    final String res = forceBrs
                            ? NativeBridge.loadProjectBrs(bytes)
                            : (isRiggedGlb ? NativeBridge.importRiggedGlb(bytes) : NativeBridge.importFile(fileName, bytes));
                    final String json = NativeBridge.getStateJson();
                    runOnUiThread(() -> {
                        if (res != null && res.startsWith("ERR:")) {
                            showErrorDialog(Strings.errTitle(), res.substring(4));
                        } else {
                            if (forceBrs || low.endsWith(".brs")) {
                                hasUnsavedChanges = false;
                                deleteAutosave();
                            } else {
                                hasUnsavedChanges = true;
                            }
                            toast(res);
                        }
                        lastOutlinerSignature = "";
                        applyStateJson(json);
                    });
                });
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog(Strings.errTitle(), String.valueOf(e.getMessage())));
            }
        }).start();
    }

    private String resolveFileName(Uri uri) {
        String name = "model.obj";
        try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) {
                    String s = c.getString(idx);
                    if (s != null && !s.isEmpty()) name = s;
                }
            }
        } catch (Exception ignored) {
        }
        return name;
    }

    // --- UI Helpers ---

    private void updateFilterHighlights() {
        for (int i = 0; i < 3; i++) {
            if (filterBtns[i] != null) {
                highlightChip(filterBtns[i], i == outlinerFilter);
            }
        }
    }

    private void showErrorDialog(String title, String message) {
        if (isFinishing() || isDestroyed()) return;
        new AlertDialog.Builder(this)
                .setTitle(title)
                .setMessage(message)
                .setPositiveButton(Strings.ok(), null)
                .show();
    }

    private LinearLayout.LayoutParams rowLp(float weight) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, weight);
        int m = dp(2);
        lp.setMargins(m, m, m, m);
        lp.gravity = Gravity.CENTER_VERTICAL;
        return lp;
    }

    private void highlightChip(TextView v, boolean active) {
        if (v == null) return;
        int pl = v.getPaddingLeft(), pt = v.getPaddingTop(), pr = v.getPaddingRight(), pb = v.getPaddingBottom();
        v.setBackground(roundBox(active ? COL_ORANGE : COL_BTN, dp(6), active ? 0xFFFFC178 : 0x33FFFFFF));
        v.setPadding(pl, pt, pr, pb);
        v.setElevation(0f);
        v.setTextColor(active ? 0xFF141518 : COL_TEXT);
    }

    private TextView chipButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        tv.setGravity(Gravity.CENTER);
        tv.setSingleLine(true);
        tv.setMaxLines(1);
        tv.setIncludeFontPadding(false);
        tv.setEllipsize(android.text.TextUtils.TruncateAt.END);
        tv.setPadding(dp(7), dp(0), dp(7), dp(0));
        tv.setMinHeight(dp(28));
        tv.setBackground(roundBox(bg, dp(6), 0x22FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(28));
        lp.gravity = Gravity.CENTER_VERTICAL;
        lp.setMarginEnd(dp(4));
        tv.setLayoutParams(lp);
        return tv;
    }

    private TextView miniButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        tv.setGravity(Gravity.CENTER);
        tv.setPadding(dp(3), dp(4), dp(3), dp(4));
        tv.setBackground(roundBox(bg, dp(5), 0x22FFFFFF));
        return tv;
    }

    private TextView railButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setGravity(Gravity.CENTER);
        tv.setBackground(roundBox(bg, dp(6), 0x33FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(42), dp(34));
        lp.bottomMargin = dp(4);
        tv.setLayoutParams(lp);
        return tv;
    }

    private TextView fullWidthButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        tv.setGravity(Gravity.CENTER);
        tv.setPadding(dp(6), dp(6), dp(6), dp(6));
        tv.setBackground(roundBox(bg, dp(6), 0x33FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(3);
        lp.bottomMargin = dp(3);
        tv.setLayoutParams(lp);
        return tv;
    }

    private View buttonGrid(String[] labels, int cols, IntCallback onClick, int bg) {
        LinearLayout grid = new LinearLayout(this);
        grid.setOrientation(LinearLayout.VERTICAL);
        LinearLayout row = null;
        for (int i = 0; i < labels.length; i++) {
            if (i % cols == 0) {
                row = new LinearLayout(this);
                row.setOrientation(LinearLayout.HORIZONTAL);
                grid.addView(row);
            }
            final int idx = i;
            TextView tv = new TextView(this);
            tv.setText(labels[i]);
            tv.setTextColor(COL_TEXT);
            tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
            tv.setGravity(Gravity.CENTER);
            tv.setPadding(dp(4), dp(6), dp(4), dp(6));
            tv.setBackground(roundBox(bg, dp(6), 0x22FFFFFF));
            LinearLayout.LayoutParams lp = rowLp(1f);
            lp.setMargins(dp(2), dp(2), dp(2), dp(2));
            tv.setLayoutParams(lp);
            tv.setOnClickListener(v -> onClick.call(idx));
            row.addView(tv);
        }
        return grid;
    }

    private TextView sectionHeader(String text) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(COL_ORANGE);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setPadding(dp(2), dp(8), dp(2), dp(4));
        return tv;
    }

    private TextView smallLabel(String text) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(COL_MUTED);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        tv.setPadding(dp(2), dp(4), dp(2), 0);
        return tv;
    }

    private void addDivider(LinearLayout parent, boolean vertical) {
        View d = new View(this);
        d.setBackgroundColor(0x44FFFFFF);
        LinearLayout.LayoutParams lp = vertical
                ? new LinearLayout.LayoutParams(dp(1), dp(20))
                : new LinearLayout.LayoutParams(dp(28), dp(1));
        if (vertical) {
            lp.setMarginStart(dp(4));
            lp.setMarginEnd(dp(6));
        } else {
            lp.topMargin = dp(3);
            lp.bottomMargin = dp(5);
        }
        parent.addView(d, lp);
    }

    private GradientDrawable roundBox(int fill, int radius, int stroke) {
        GradientDrawable gd = new GradientDrawable();
        gd.setColor(fill);
        gd.setCornerRadius(radius);
        if (stroke != 0) gd.setStroke(dp(1), stroke);
        return gd;
    }

    private int dp(float v) {
        return (int) TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics());
    }

    private void recordLog(String level, String msg) {
        if (msg == null || msg.isEmpty()) return;
        String ts = new java.text.SimpleDateFormat("HH:mm:ss.SSS", Locale.ROOT).format(new java.util.Date());
        String line = "[" + ts + "] [" + level + "] " + msg;
        synchronized (appLogs) {
            if (appLogs.size() >= 300) {
                appLogs.remove(0);
            }
            appLogs.add(line);
        }
    }

    private String buildLogsText(int filterMode) {
        // filterMode: 0=All, 1=Errors, 2=Actions/Toasts
        StringBuilder sb = new StringBuilder();
        synchronized (appLogs) {
            for (String line : appLogs) {
                if (filterMode == 1 && !line.contains("[ERR]") && !line.contains("FAIL") && !line.contains("CRASH")) {
                    continue;
                }
                if (filterMode == 2 && !line.contains("[ACT]") && !line.contains("[UI]") && !line.contains("[STS]")) {
                    continue;
                }
                sb.append(line).append('\n');
            }
        }
        return sb.length() == 0 ? Strings.t("(No matching log entries yet)", "(لا توجد سجلات مطابقة بعد)") : sb.toString();
    }

    private void showLogsDialog() {
        final int[] filter = {0};
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(10), dp(8), dp(10), dp(6));

        LinearLayout filterRow = new LinearLayout(this);
        filterRow.setOrientation(LinearLayout.HORIZONTAL);
        final TextView logTv = new TextView(this);
        logTv.setTypeface(Typeface.MONOSPACE);
        logTv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.5f);
        logTv.setTextColor(0xFFD6E4F0);
        logTv.setBackground(roundBox(0xFF12151B, dp(6), 0x33FFFFFF));
        logTv.setPadding(dp(8), dp(8), dp(8), dp(8));
        logTv.setTextIsSelectable(true);
        logTv.setText(buildLogsText(0));

        String[] fLabels = {Strings.t("All", "الكل"), Strings.t("Errors", "الأخطاء"), Strings.t("Actions", "الأحداث")};
        final TextView[] fBtns = new TextView[3];
        for (int i = 0; i < 3; i++) {
            final int fi = i;
            TextView b = chipButton(fLabels[i], i == 0 ? COL_ORANGE : COL_BTN, i == 0 ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(v -> {
                filter[0] = fi;
                for (int k = 0; k < 3; k++) {
                    fBtns[k].setBackground(roundBox(k == fi ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    fBtns[k].setTextColor(k == fi ? 0xFF1A1B1E : Color.WHITE);
                }
                logTv.setText(buildLogsText(fi));
            });
            fBtns[i] = b;
            filterRow.addView(b, rowLp(1f));
        }
        box.addView(filterRow);

        ScrollView sv = new ScrollView(this);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(320));
        slp.topMargin = dp(6);
        sv.addView(logTv);
        box.addView(sv, slp);

        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Live Logs & Diagnostics (v6.5.0)", "سجل الأحداث والتشخيص (v6.5.0)"))
                .setView(box)
                .setPositiveButton(Strings.t("Export .txt", "حفظ السجل"), (d, w) ->
                        showSaveOrShareDialog("blender_rs_log.txt", "text/plain",
                                buildLogsText(0).getBytes(StandardCharsets.UTF_8)))
                .setNeutralButton(Strings.t("Copy", "نسخ"), (d, w) -> {
                    android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
                    if (cm != null) {
                        cm.setPrimaryClip(android.content.ClipData.newPlainText("BlenderRS Logs", buildLogsText(filter[0])));
                        Toast.makeText(this, Strings.t("Logs copied", "تم نسخ السجل"), Toast.LENGTH_SHORT).show();
                    }
                })
                .setNegativeButton(Strings.t("Clear", "مسح"), (d, w) -> {
                    synchronized (appLogs) { appLogs.clear(); }
                    recordLog("SYS", "Logs cleared");
                })
                .show();
    }

    private void toast(String msg) {
        if (msg != null && !msg.isEmpty()) {
            recordLog(msg.toLowerCase(Locale.ROOT).contains("err") || msg.toLowerCase(Locale.ROOT).contains("fail") ? "ERR" : "UI", msg);
            Toast.makeText(this, msg, Toast.LENGTH_SHORT).show();
        }
    }

    private String lastProfilerSummary = "OpenGL ES 3.0 · Profiler ready";

    private void showScriptDialog() {
        final EditText input = new EditText(this);
        input.setMinLines(4);
        input.setText(NativeBridge.getScriptPreset(0));
        input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f);
        input.setTypeface(Typeface.MONOSPACE);
        new AlertDialog.Builder(this)
                .setTitle("Safe Procedural Script (v2.0 DSL)")
                .setView(input)
                .setPositiveButton("Run", (d, w) -> {
                    final String src = input.getText().toString();
                    runResultAndSync(() -> NativeBridge.runScript(src));
                })
                .setNeutralButton("Forest Preset", (d, w) -> {
                    final String src = NativeBridge.getScriptPreset(1);
                    runResultAndSync(() -> NativeBridge.runScript(src));
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    private void toggleProfilerHud() {
        if (glView == null) return;
        glView.queueEvent(() -> {
            final String json = NativeBridge.getStateJson();
            runOnUiThread(() -> {
                try {
                    JSONObject s = new JSONObject(json);
                    JSONObject v2 = s.optJSONObject("v2");
                    if (v2 != null) {
                        lastProfilerSummary = String.format(
                                "Backend: %s\nObjects: %d | Bones: %d | Tracks: %d\nVerts: %d | Tris: %d\nEst. RAM: %d KB | Undo: %d\nStatus: %s\n\nKeyboard (DeX/Tablet):\nG/R/S Move/Rot/Scale | X/Y/Z Axis\nTab Mode | Space Play | Ctrl+Z Undo | H Profiler",
                                v2.optString("backend", "OpenGL ES 3.0"),
                                v2.optInt("objects", 0),
                                v2.optInt("bones", 0),
                                v2.optInt("tracks", 0),
                                v2.optInt("verts", 0),
                                v2.optInt("tris", 0),
                                v2.optInt("ramKb", 0),
                                v2.optInt("undo", 0),
                                v2.optString("warn", "OK")
                        );
                    }
                } catch (Exception ignored) {}
                new AlertDialog.Builder(this)
                        .setTitle("Profiler HUD & Shortcuts (v2.0.0)")
                        .setMessage(lastProfilerSummary)
                        .setPositiveButton(Strings.close(), null)
                        .show();
            });
        });
    }

    @Override
    public boolean onKeyDown(int keyCode, android.view.KeyEvent event) {
        if (glView != null && !(getCurrentFocus() instanceof EditText)) {
            boolean ctrl = event.isCtrlPressed();
            boolean shift = event.isShiftPressed();
            switch (keyCode) {
                case android.view.KeyEvent.KEYCODE_G:
                    runAndSync(() -> NativeBridge.setToolMode(1));
                    return true;
                case android.view.KeyEvent.KEYCODE_R:
                    runAndSync(() -> NativeBridge.setToolMode(2));
                    return true;
                case android.view.KeyEvent.KEYCODE_S:
                    runAndSync(() -> NativeBridge.setToolMode(3));
                    return true;
                case android.view.KeyEvent.KEYCODE_X:
                    runAndSync(() -> NativeBridge.setAxisConstraint(1));
                    return true;
                case android.view.KeyEvent.KEYCODE_Y:
                    runAndSync(() -> NativeBridge.setAxisConstraint(2));
                    return true;
                case android.view.KeyEvent.KEYCODE_Z:
                    if (ctrl) {
                        if (shift) runAndSync(NativeBridge::redo);
                        else runAndSync(NativeBridge::undo);
                    } else {
                        runAndSync(() -> NativeBridge.setAxisConstraint(3));
                    }
                    return true;
                case android.view.KeyEvent.KEYCODE_TAB:
                    runResultAndSync(() -> NativeBridge.setInteractionMode((curMode + 1) % 5));
                    return true;
                case android.view.KeyEvent.KEYCODE_SPACE:
                    if (tlPlayBtn != null) tlPlayBtn.performClick();
                    return true;
                case android.view.KeyEvent.KEYCODE_H:
                    toggleProfilerHud();
                    return true;
                case android.view.KeyEvent.KEYCODE_FORWARD_DEL:
                    runResultAndSync(() -> NativeBridge.editAction(6));
                    return true;
            }
        }
        return super.onKeyDown(keyCode, event);
    }

    private void applySafeInsets() {
        int t = Math.max(dp(8), safeTopPx + dp(6));
        int b = Math.max(dp(6), safeBottomPx + dp(4));
        int topBarReserve = (topBarLayout == 1 && topCompactOpenGroup >= 0) ? dp(94) : dp(52);
        boolean kbOpen = imeBottomPx > dp(80);
        int kbMargin = kbOpen ? (imeBottomPx + dp(8)) : (b + dp(84));

        if (topBarView != null && topBarView.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) topBarView.getLayoutParams();
            lp.topMargin = t;
            topBarView.setLayoutParams(lp);
        }
        if (leftRailView != null && leftRailView.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) leftRailView.getLayoutParams();
            lp.topMargin = t + topBarReserve;
            lp.bottomMargin = kbMargin;
            lp.gravity = ((sideBarPos == 1) ? Gravity.END : Gravity.START)
                    | ((sideBarLayout == 1 || kbOpen) ? Gravity.BOTTOM : Gravity.CENTER_VERTICAL);
            lp.leftMargin = (sideBarPos == 1) ? 0 : dp(8);
            lp.rightMargin = (sideBarPos == 1) ? dp(8) : 0;
            leftRailView.setLayoutParams(lp);
        }
        if (rightDrawer != null && rightDrawer.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) rightDrawer.getLayoutParams();
            lp.topMargin = t + topBarReserve;
            lp.bottomMargin = kbMargin;
            lp.gravity = (sideBarPos == 1) ? Gravity.START : Gravity.END;
            rightDrawer.setLayoutParams(lp);
        }
        if (bottomBarView != null && bottomBarView.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) bottomBarView.getLayoutParams();
            lp.bottomMargin = b;
            bottomBarView.setLayoutParams(lp);
        }
        if (timelineBar != null && timelineBar.getLayoutParams() instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) timelineBar.getLayoutParams();
            lp.bottomMargin = b + dp(34);
            timelineBar.setLayoutParams(lp);
        }
    }

    private void toggleLanguageKeepEditor() {
        getSharedPreferences("bmrs_prefs", MODE_PRIVATE).edit().putBoolean("skip_home_once", true).apply();
        Strings.toggle(this);
        recreate();
    }

    private void scheduleSmartInspectorJump(final String query) {
        if (pendingSearchJump != null) {
            animHandler.removeCallbacks(pendingSearchJump);
        }
        if (query == null || query.length() < 2 || inspectorContent == null || inspectorScroll == null) return;
        pendingSearchJump = () -> {
            // Switch to "All" workspace if needed so hidden sections become searchable
            View match = findMatchingView(inspectorContent, query, false);
            if (match == null && activeWorkspace != 0) {
                activeWorkspace = 0;
                applyWorkspaceFilter();
                match = findMatchingView(inspectorContent, query, true);
            }
            if (match != null) {
                final View target = match;
                target.post(() -> {
                    if (inspectorScroll == null || inspectorContent == null) return;
                    int y = 0;
                    View cur = target;
                    while (cur != null && cur != inspectorContent && cur.getParent() instanceof View) {
                        y += cur.getTop();
                        cur = (View) cur.getParent();
                    }
                    int scrollY = Math.max(0, y - dp(60));
                    inspectorScroll.smoothScrollTo(0, scrollY);
                    pulseWhiteRing(target);
                });
            }
        };
        animHandler.postDelayed(pendingSearchJump, 120);
    }

    private View findMatchingView(View node, String q, boolean includeGone) {
        if (node == null) return null;
        if (!includeGone && node.getVisibility() != View.VISIBLE) return null;
        if (node instanceof TextView && !(node instanceof EditText)) {
            CharSequence cs = ((TextView) node).getText();
            if (cs != null && cs.toString().toLowerCase(Locale.ROOT).contains(q)) {
                return node;
            }
        }
        if (node instanceof ViewGroup) {
            ViewGroup vg = (ViewGroup) node;
            for (int i = 0; i < vg.getChildCount(); i++) {
                View found = findMatchingView(vg.getChildAt(i), q, includeGone);
                if (found != null) return found;
            }
        }
        return null;
    }

    private void pulseWhiteRing(final View target) {
        if (target == null || rootLayout == null) return;
        final int[] loc = new int[2];
        final int[] rootLoc = new int[2];
        target.getLocationOnScreen(loc);
        rootLayout.getLocationOnScreen(rootLoc);
        int cx = loc[0] - rootLoc[0] + target.getWidth() / 2;
        int cy = loc[1] - rootLoc[1] + target.getHeight() / 2;
        int baseSize = Math.max(dp(44), Math.min(dp(110), Math.max(target.getWidth(), target.getHeight()) + dp(14)));

        final View ring = new View(this);
        android.graphics.drawable.GradientDrawable gd = new android.graphics.drawable.GradientDrawable();
        gd.setShape(android.graphics.drawable.GradientDrawable.OVAL);
        gd.setColor(0x22FFFFFF);
        gd.setStroke(dp(3), Color.WHITE);
        ring.setBackground(gd);

        FrameLayout.LayoutParams rlp = new FrameLayout.LayoutParams(baseSize, baseSize);
        rlp.leftMargin = cx - baseSize / 2;
        rlp.topMargin = cy - baseSize / 2;
        ring.setPivotX(baseSize / 2f);
        ring.setPivotY(baseSize / 2f);
        ring.setScaleX(0.55f);
        ring.setScaleY(0.55f);
        ring.setAlpha(0.95f);
        rootLayout.addView(ring, rlp);

        ring.animate()
                .scaleX(1.35f)
                .scaleY(1.35f)
                .alpha(0f)
                .setDuration(750)
                .withEndAction(() -> {
                    if (rootLayout != null) rootLayout.removeView(ring);
                })
                .start();
    }

    private LinearLayout buildHomeScreen() {
        LinearLayout overlay = new LinearLayout(this);
        overlay.setOrientation(LinearLayout.VERTICAL);
        overlay.setGravity(Gravity.CENTER);
        overlay.setBackgroundColor(0xF215171C);
        overlay.setClickable(true);
        overlay.setFocusable(true);
        overlay.setPadding(dp(24), dp(24), dp(24), dp(24));

        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setGravity(Gravity.CENTER_HORIZONTAL);
        card.setBackground(roundBox(0xFF20232B, dp(16), 0xFF3E4452));
        card.setPadding(dp(22), dp(24), dp(22), dp(22));

        TextView title = new TextView(this);
        title.setText("BLENDER MOBILE RS");
        title.setTextColor(COL_ORANGE);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        card.addView(title);

        TextView sub = new TextView(this);
        sub.setText(Strings.t("Pure Rust 3D Editor · v7.4.0", "محرر ثلاثي الأبعاد بـ Rust · v7.4.0"));
        sub.setTextColor(COL_MUTED);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f);
        sub.setPadding(0, dp(4), 0, dp(18));
        card.addView(sub);

        TextView resumeBtn = fullWidthButton(Strings.t("Resume Current Scene", "متابعة المشهد الحالي"), COL_ORANGE, 0xFF141518);
        resumeBtn.setTypeface(Typeface.DEFAULT_BOLD);
        resumeBtn.setPadding(dp(12), dp(11), dp(12), dp(11));
        resumeBtn.setOnClickListener(v -> showHomeScreen(false));
        card.addView(resumeBtn);

        TextView newBtn = fullWidthButton(Strings.t("New Empty Scene", "مشهد جديد"), 0xFF2D5944, Color.WHITE);
        newBtn.setPadding(dp(12), dp(10), dp(12), dp(10));
        newBtn.setOnClickListener(v -> {
            showHomeScreen(false);
            runAndSync(NativeBridge::resetScene);
        });
        card.addView(newBtn);

        TextView openBtn = fullWidthButton(Strings.t("Open Project (.brs)", "فتح مشروع (.brs)"), 0xFF4D3B6E, Color.WHITE);
        openBtn.setPadding(dp(12), dp(10), dp(12), dp(10));
        openBtn.setOnClickListener(v -> {
            showHomeScreen(false);
            launchOpenBrs();
        });
        card.addView(openBtn);

        TextView impBtn = fullWidthButton(Strings.t("Import 3D Model (GLB / OBJ / STL)", "استيراد نموذج 3D"), 0xFF2F486E, Color.WHITE);
        impBtn.setPadding(dp(12), dp(10), dp(12), dp(10));
        impBtn.setOnClickListener(v -> {
            showHomeScreen(false);
            launchImportPicker();
        });
        card.addView(impBtn);

        TextView langBtn = fullWidthButton(Strings.t("Language: English (Switch)", "اللغة: العربية (تبديل)"), 0xFF343844, COL_TEXT);
        langBtn.setPadding(dp(12), dp(9), dp(12), dp(9));
        langBtn.setOnClickListener(v -> {
            Strings.toggle(this);
            recreate();
        });
        card.addView(langBtn);

        TextView exitBtn = fullWidthButton(Strings.t("Exit App", "خروج من التطبيق"), 0xFF5A2A2A, 0xFFFFD8D8);
        exitBtn.setPadding(dp(12), dp(9), dp(12), dp(9));
        exitBtn.setOnClickListener(v -> finish());
        card.addView(exitBtn);

        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                Math.min(dp(340), getResources().getDisplayMetrics().widthPixels - dp(40)),
                ViewGroup.LayoutParams.WRAP_CONTENT);
        overlay.addView(card, clp);
        return overlay;
    }

    private void showHomeScreen(boolean show) {
        if (homeScreenOverlay == null) return;
        if (show) {
            curAnimPlaying = false;
            animHandler.removeCallbacks(animTickRunnable);
            homeScreenOverlay.setVisibility(View.VISIBLE);
        } else {
            homeScreenOverlay.setVisibility(View.GONE);
            applyImmersiveMode();
            syncState();
        }
    }

    private void showFileMenuDialog() {
        String[] items = {
                Strings.t("Home Screen", "الصفحة الرئيسية"),
                Strings.t("Save Project (.brs)", "حفظ مشروع (.brs)"),
                Strings.t("Open Project (.brs)", "فتح مشروع (.brs)"),
                Strings.t("Import 3D Model", "استيراد نموذج 3D"),
                Strings.t("Import Rigged GLB (Skins/Anim)", "استيراد GLB متحرك (عظام وحركة)"),
                Strings.t("Import glTF Folder", "استيراد مجلد glTF"),
                Strings.t("Export...", "تصدير متقدم..."),
                Strings.t("Share GLB", "مشاركة GLB"),
                Strings.t("3D Print Check", "فحص الطباعة 3D"),
                Strings.t("Language: AR / EN", "تبديل اللغة AR / EN"),
                Strings.t("Profiler HUD & Shortcuts", "لوحة الأداء والاختصارات"),
                Strings.t("Split View (Dual Camera)", "منظور مزدوج (Split View)"),
                Strings.t("Settings & Brushes", "الإعدادات والفرش"),
                Strings.t("Live Logs & Errors", "سجل الأحداث والأخطاء"),
                Strings.t("Exit App", "خروج من التطبيق")
        };
        new AlertDialog.Builder(this)
                .setTitle(Strings.t("File", "ملف"))
                .setItems(items, (d, which) -> {
                    switch (which) {
                        case 0: showHomeScreen(true); break;
                        case 1: launchSaveBrs(); break;
                        case 2: launchOpenBrs(); break;
                        case 3: launchImportPicker(); break;
                        case 4: launchRiggedGlbImport(); break;
                        case 5: launchFolderImport(); break;
                        case 6: showExportDialog(); break;
                        case 7: exportAndShareOrSave(0, false, true, 1.0f, false, true); break;
                        case 8: showPrintCheckDialog(); break;
                        case 9: toggleLanguageKeepEditor(); break;
                        case 10: toggleProfilerHud(); break;
                        case 11: showSplitViewDialog(2); break;
                        case 12: showSettingsDialog(); break;
                        case 13: showLogsDialog(); break;
                        case 14: finish(); break;
                    }
                })
                .setNegativeButton(Strings.cancel(), null)
                .show();
    }

    @Override
    public void onBackPressed() {
        if (uvOverlayPanel != null && uvOverlayPanel.getVisibility() == View.VISIBLE) {
            uvOverlayPanel.setVisibility(View.GONE);
            highlightChip(uvToggleBtn, false);
            return;
        }
        if (shaderOverlayPanel != null && shaderOverlayPanel.getVisibility() == View.VISIBLE) {
            shaderOverlayPanel.setVisibility(View.GONE);
            highlightChip(shdToggleBtn, false);
            return;
        }
        if (graphOverlayPanel != null && graphOverlayPanel.getVisibility() == View.VISIBLE) {
            graphOverlayPanel.setVisibility(View.GONE);
            highlightChip(graphToggleBtn, false);
            return;
        }
        if (rightDrawer != null && rightDrawer.getVisibility() == View.VISIBLE) {
            rightDrawer.setVisibility(View.GONE);
            if (panelToggleBtn != null && topBarLayout != 1) panelToggleBtn.setText(Strings.inspector());
            else if (panelToggleBtn != null) panelToggleBtn.setBackground(roundBox(COL_ORANGE, dp(6), 0x44FFFFFF));
            return;
        }
        if (homeScreenOverlay != null && homeScreenOverlay.getVisibility() != View.VISIBLE) {
            showHomeScreen(true);
            return;
        }
        super.onBackPressed();
    }

    private File getUserAssetsDir() {
        File d = new File(getFilesDir(), "user_assets");
        if (!d.exists()) d.mkdirs();
        return d;
    }

    private void saveUserAssetAsync() {
        new Thread(() -> {
            final byte[] data = NativeBridge.exportActiveAssetBytes();
            runOnUiThread(() -> {
                if (data == null || data.length < 14) {
                    showErrorDialog("Save Asset", "Select a mesh object first.");
                    return;
                }
                final EditText et = new EditText(this);
                et.setHint("MyAsset");
                et.setText("asset_" + (System.currentTimeMillis() % 10000));
                new AlertDialog.Builder(this)
                        .setTitle(Strings.t("Save User Asset", "حفظ أصل دائم"))
                        .setView(et)
                        .setPositiveButton(Strings.t("Save", "حفظ"), (d, w) -> {
                            String raw = et.getText().toString().trim().replaceAll("[^a-zA-Z0-9_-]", "_");
                            if (raw.isEmpty()) raw = "asset";
                            File out = new File(getUserAssetsDir(), raw + ".bast");
                            try (FileOutputStream fos = new FileOutputStream(out)) {
                                fos.write(data);
                                toast(Strings.t("Saved: ", "تم الحفظ: ") + out.getName());
                            } catch (Exception e) {
                                showErrorDialog("Save Asset", e.getMessage());
                            }
                        })
                        .setNegativeButton(Strings.cancel(), null)
                        .show();
            });
        }).start();
    }

    private void showUserAssetsDialog() {
        File[] files = getUserAssetsDir().listFiles((d, n) -> n.endsWith(".bast"));
        if (files == null || files.length == 0) {
            toast(Strings.t("No saved assets yet", "لا توجد أصول محفوظة بعد"));
            return;
        }
        String[] names = new String[files.length];
        for (int i = 0; i < files.length; i++) names[i] = files[i].getName().replace(".bast", "");
        new AlertDialog.Builder(this)
                .setTitle(Strings.t("My Saved Assets", "أصولي المحفوظة"))
                .setItems(names, (d, idx) -> {
                    final File f = files[idx];
                    new Thread(() -> {
                        try {
                            byte[] bytes = readAllBytes(f);
                            final String msg = NativeBridge.importAssetBytes(bytes);
                            runOnUiThread(() -> {
                                toast(msg.startsWith("ERR:") ? msg.substring(4) : msg);
                                syncState();
                            });
                        } catch (Exception e) {
                            runOnUiThread(() -> showErrorDialog("Load Asset", e.getMessage()));
                        }
                    }).start();
                })
                .setNegativeButton(Strings.close(), null)
                .show();
    }

    private byte[] readAllBytes(File f) throws Exception {
        byte[] buf = new byte[(int) f.length()];
        try (java.io.FileInputStream fis = new java.io.FileInputStream(f)) {
            int off = 0;
            while (off < buf.length) {
                int r = fis.read(buf, off, buf.length - off);
                if (r < 0) break;
                off += r;
            }
        }
        return buf;
    }

    private void showSplitViewDialog(final int preset) {
        final String[] views = {
                Strings.t("Front", "أمام"),
                Strings.t("Right", "يمين"),
                Strings.t("Top", "أعلى"),
                Strings.t("Back", "خلف")
        };
        toast(Strings.t("Rendering Split View...", "جاري تصيير المنظور الثانوي..."));
        new Thread(() -> {
            final byte[] png = NativeBridge.renderSplitViewPng(preset, 384, 272);
            runOnUiThread(() -> {
                if (png == null || png.length < 24) {
                    toast("Split View failed");
                    return;
                }
                android.graphics.Bitmap bmp = android.graphics.BitmapFactory.decodeByteArray(png, 0, png.length);
                android.widget.ImageView iv = new android.widget.ImageView(this);
                iv.setAdjustViewBounds(true);
                iv.setImageBitmap(bmp);
                iv.setPadding(dp(6), dp(6), dp(6), dp(6));
                final android.graphics.Bitmap[] curBmp = new android.graphics.Bitmap[]{bmp};
                new AlertDialog.Builder(this)
                        .setTitle("Split View (4 spp) — " + views[Math.max(0, Math.min(3, preset))])
                        .setView(iv)
                        .setPositiveButton(Strings.t("Next Angle", "الزاوية التالية"), (d, w) -> showSplitViewDialog((preset + 1) % 4))
                        .setNeutralButton(Strings.t("Save PNG", "حفظ PNG"), (d, w) -> showSaveOrShareDialog("split_view.png", "image/png", png))
                        .setNegativeButton(Strings.close(), null)
                        .show();
            });
        }).start();
    }

    private void showSettingsDialog() {
        final android.content.SharedPreferences prefs = getSharedPreferences("bmrs_prefs", MODE_PRIVATE);
        LinearLayout rootDlg = new LinearLayout(this);
        rootDlg.setOrientation(LinearLayout.VERTICAL);
        rootDlg.setPadding(dp(10), dp(6), dp(10), dp(4));

        // Blender-style horizontal tab strip (6 tabs)
        HorizontalScrollView tabScroll = new HorizontalScrollView(this);
        tabScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout tabRow = new LinearLayout(this);
        tabRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] tabTitles = {
                Strings.t("Interface", "الواجهة"),
                Strings.t("Themes", "السمات"),
                Strings.t("Viewport", "المشهد"),
                Strings.t("Edit/Paint", "التحرير/الرسم"),
                Strings.t("System", "النظام"),
                Strings.t("Save/Load", "الحفظ")
        };
        final TextView[] tabBtns = new TextView[tabTitles.length];
        final LinearLayout[] tabPanels = new LinearLayout[tabTitles.length];

        ScrollView sv = new ScrollView(this);
        LinearLayout panelHolder = new LinearLayout(this);
        panelHolder.setOrientation(LinearLayout.VERTICAL);
        panelHolder.setPadding(dp(4), dp(8), dp(4), dp(8));

        for (int i = 0; i < tabTitles.length; i++) {
            final int ti = i;
            LinearLayout p = new LinearLayout(this);
            p.setOrientation(LinearLayout.VERTICAL);
            p.setVisibility(i == 0 ? View.VISIBLE : View.GONE);
            tabPanels[i] = p;
            panelHolder.addView(p);

            TextView tb = chipButton(tabTitles[i], i == 0 ? COL_ORANGE : COL_BTN,
                    i == 0 ? 0xFF1A1B1E : Color.WHITE);
            tb.setOnClickListener(v -> {
                for (int k = 0; k < tabTitles.length; k++) {
                    tabPanels[k].setVisibility(k == ti ? View.VISIBLE : View.GONE);
                    tabBtns[k].setBackground(roundBox(k == ti ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    tabBtns[k].setTextColor(k == ti ? 0xFF1A1B1E : Color.WHITE);
                }
            });
            tabBtns[i] = tb;
            tabRow.addView(tb);
        }
        tabScroll.addView(tabRow);
        rootDlg.addView(tabScroll);
        sv.addView(panelHolder);
        LinearLayout.LayoutParams svLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(340));
        rootDlg.addView(sv, svLp);

        String[] bgLabels = {Strings.t("Solid", "داكن"), Strings.t("Glass", "زجاجي"), Strings.t("None", "بدون")};

        // --- TAB 0: INTERFACE ---
        LinearLayout pInt = tabPanels[0];
        pInt.addView(sectionHeader(Strings.t("TOP BAR", "الشريط العلوي")));
        LinearLayout topLayRow = new LinearLayout(this);
        final TextView[] topLayBtns = new TextView[2];
        String[] topLayLabels = {Strings.t("Classic", "العادي"), Strings.t("Compact 10", "مدمج (10)")};
        for (int i = 0; i < 2; i++) {
            final int v = i;
            TextView b = chipButton(topLayLabels[i], topBarLayout == v ? COL_ORANGE : COL_BTN,
                    topBarLayout == v ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(view -> {
                topBarLayout = v;
                prefs.edit().putInt("top_bar_layout", v).apply();
                for (int k = 0; k < 2; k++) {
                    topLayBtns[k].setBackground(roundBox(k == v ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    topLayBtns[k].setTextColor(k == v ? 0xFF1A1B1E : Color.WHITE);
                }
                rebuildTopBarInPlace();
                toast(topLayLabels[v]);
            });
            topLayBtns[i] = b;
            topLayRow.addView(b, rowLp(1f));
        }
        pInt.addView(topLayRow);

        pInt.addView(smallLabel(Strings.t("Top Bar Background", "خلفية الشريط العلوي")));
        LinearLayout topBgRow = new LinearLayout(this);
        final TextView[] topBgBtns = new TextView[3];
        for (int i = 0; i < 3; i++) {
            final int v = i;
            TextView b = chipButton(bgLabels[i], topBarBg == v ? COL_ORANGE : COL_BTN,
                    topBarBg == v ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(view -> {
                topBarBg = v;
                prefs.edit().putInt("top_bar_bg", v).apply();
                for (int k = 0; k < 3; k++) {
                    topBgBtns[k].setBackground(roundBox(k == v ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    topBgBtns[k].setTextColor(k == v ? 0xFF1A1B1E : Color.WHITE);
                }
                rebuildTopBarInPlace();
            });
            topBgBtns[i] = b;
            topBgRow.addView(b, rowLp(1f));
        }
        pInt.addView(topBgRow);

        pInt.addView(sectionHeader(Strings.t("SIDE TOOL BAR", "شريط الأدوات العمودي")));
        LinearLayout sideLayRow = new LinearLayout(this);
        final TextView[] sideLayBtns = new TextView[2];
        String[] sideLayLabels = {Strings.t("Classic", "العادي"), Strings.t("Compact 5", "مدمج (5)")};
        for (int i = 0; i < 2; i++) {
            final int v = i;
            TextView b = chipButton(sideLayLabels[i], sideBarLayout == v ? COL_ORANGE : COL_BTN,
                    sideBarLayout == v ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(view -> {
                sideBarLayout = v;
                prefs.edit().putInt("side_bar_layout", v).apply();
                for (int k = 0; k < 2; k++) {
                    sideLayBtns[k].setBackground(roundBox(k == v ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    sideLayBtns[k].setTextColor(k == v ? 0xFF1A1B1E : Color.WHITE);
                }
                rebuildSideBarInPlace();
            });
            sideLayBtns[i] = b;
            sideLayRow.addView(b, rowLp(1f));
        }
        pInt.addView(sideLayRow);

        LinearLayout sideBgRow = new LinearLayout(this);
        final TextView[] sideBgBtns = new TextView[3];
        for (int i = 0; i < 3; i++) {
            final int v = i;
            TextView b = chipButton(bgLabels[i], sideBarBg == v ? COL_ORANGE : COL_BTN,
                    sideBarBg == v ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(view -> {
                sideBarBg = v;
                prefs.edit().putInt("side_bar_bg", v).apply();
                for (int k = 0; k < 3; k++) {
                    sideBgBtns[k].setBackground(roundBox(k == v ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    sideBgBtns[k].setTextColor(k == v ? 0xFF1A1B1E : Color.WHITE);
                }
                applySideBarPositionAndBg();
            });
            sideBgBtns[i] = b;
            sideBgRow.addView(b, rowLp(1f));
        }
        pInt.addView(sideBgRow);

        pInt.addView(smallLabel(Strings.t("Position (Inspector auto-flips)", "المكان (تتكيف اللوحة تلقائياً)")));
        LinearLayout sidePosRow = new LinearLayout(this);
        final TextView[] sidePosBtns = new TextView[2];
        String[] posLabels = {Strings.t("Left", "يسار"), Strings.t("Right", "يمين")};
        for (int i = 0; i < 2; i++) {
            final int v = i;
            TextView b = chipButton(posLabels[i], sideBarPos == v ? COL_ORANGE : COL_BTN,
                    sideBarPos == v ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(view -> {
                sideBarPos = v;
                prefs.edit().putInt("side_bar_pos", v).apply();
                for (int k = 0; k < 2; k++) {
                    sidePosBtns[k].setBackground(roundBox(k == v ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    sidePosBtns[k].setTextColor(k == v ? 0xFF1A1B1E : Color.WHITE);
                }
                applySideBarPositionAndBg();
                applySafeInsets();
            });
            sidePosBtns[i] = b;
            sidePosRow.addView(b, rowLp(1f));
        }
        pInt.addView(sidePosRow);

        pInt.addView(smallLabel(Strings.t("Panels Visibility", "إظهار/إخفاء الأشرطة")));
        LinearLayout visRow = new LinearLayout(this);
        TextView togTimeline = chipButton(Strings.t("Timeline", "الخط الزمني"), COL_BTN, Color.WHITE);
        togTimeline.setOnClickListener(v -> {
            if (timelineBar != null) {
                boolean show = timelineBar.getVisibility() != View.VISIBLE;
                timelineBar.setVisibility(show ? View.VISIBLE : View.GONE);
                recordLog("UI", "Timeline visibility -> " + show);
            }
        });
        TextView togBottom = chipButton(Strings.t("Status Bar", "الشريط السفلي"), COL_BTN, Color.WHITE);
        togBottom.setOnClickListener(v -> {
            if (bottomBarView != null) {
                boolean show = bottomBarView.getVisibility() != View.VISIBLE;
                bottomBarView.setVisibility(show ? View.VISIBLE : View.GONE);
                recordLog("UI", "Bottom bar visibility -> " + show);
            }
        });
        visRow.addView(togTimeline, rowLp(1f));
        visRow.addView(togBottom, rowLp(1f));
        pInt.addView(visRow);

        // --- TAB 1: THEMES ---
        LinearLayout pTh = tabPanels[1];
        pTh.addView(sectionHeader(Strings.t("UI THEME (v6.7)", "سمة الواجهة (v6.7)")));
        String[] thNames = {
                Strings.t("Dark Blender", "داكن Blender"),
                Strings.t("Midnight", "منتصف الليل"),
                Strings.t("Slate", "رمادي أزرق"),
                Strings.t("OLED Black", "أسود OLED")
        };
        pTh.addView(buttonGrid(thNames, 2, tid -> {
            prefs.edit().putInt("ui_theme", tid).apply();
            applyUiTheme(tid);
            toast("Theme: " + thNames[tid]);
        }, COL_BTN));

        pTh.addView(sectionHeader(Strings.t("SPLASH SCREEN", "شاشة البداية")));
        boolean splashOn = prefs.getBoolean("splash_enabled", true);
        TextView splashTog = fullWidthButton(
                splashOn ? Strings.t("Splash Screen: ON (6s Logo)", "شاشة البداية: مفعّلة (6 ثوانٍ)")
                         : Strings.t("Splash Screen: OFF", "شاشة البداية: متوقفة"),
                splashOn ? 0xFF2B463A : COL_BTN, Color.WHITE);
        splashTog.setOnClickListener(v -> {
            boolean next = !prefs.getBoolean("splash_enabled", true);
            prefs.edit().putBoolean("splash_enabled", next).apply();
            splashTog.setText(next ? Strings.t("Splash Screen: ON (6s Logo)", "شاشة البداية: مفعّلة (6 ثوانٍ)")
                                   : Strings.t("Splash Screen: OFF", "شاشة البداية: متوقفة"));
            toast("Splash: " + (next ? "ON" : "OFF"));
        });
        pTh.addView(splashTog);

        // --- TAB 2: VIEWPORT ---
        LinearLayout pVp = tabPanels[2];
        pVp.addView(sectionHeader(Strings.t("CAMERA & VIEWPORT", "الكاميرا والمشهد")));
        pVp.addView(smallLabel(Strings.t("Camera Field of View (FOV: 25°–90°)", "زاوية رؤية الكاميرا (FOV)")));
        SeekBar fovBar = new SeekBar(this);
        fovBar.setMax(65);
        fovBar.setProgress(Math.max(0, Math.min(65, prefs.getInt("cam_fov", 46) - 25)));
        fovBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser) return;
                final float fov = 25 + p;
                prefs.edit().putInt("cam_fov", (int) fov).apply();
                glView.queueRenderAction(() -> NativeBridge.setCameraFov(fov));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) { syncState(); }
        });
        pVp.addView(fovBar);

        LinearLayout vpRow = new LinearLayout(this);
        TextView snapCfgBtn = chipButton(Strings.t("Snap Settings", "إعدادات الالتقاط"), 0xFF2B4652, COL_CYAN);
        snapCfgBtn.setOnClickListener(v -> showSnapDialog());
        TextView gridCfgBtn = chipButton(Strings.t("Grid", "الشبكة"), COL_BTN, Color.WHITE);
        gridCfgBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleGrid));
        TextView orthoCfgBtn = chipButton(Strings.t("Persp/Ortho", "منظور"), COL_BTN, Color.WHITE);
        orthoCfgBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleOrtho));
        vpRow.addView(snapCfgBtn, rowLp(1.2f));
        vpRow.addView(gridCfgBtn, rowLp(0.8f));
        vpRow.addView(orthoCfgBtn, rowLp(1f));
        pVp.addView(vpRow);

        pVp.addView(smallLabel(Strings.t("Viewport Style (v7.4)", "نمط منطقة المعاينة (v7.4)")));
        LinearLayout vpStyleRow = new LinearLayout(this);
        final TextView[] vpStyleBtns = new TextView[2];
        String[] vpStyleLabels = {Strings.t("Blender Horizon", "Blender لانهائي"), Strings.t("Roblox Studio", "Roblox Studio")};
        for (int i = 0; i < 2; i++) {
            final int st = i;
            TextView sb = chipButton(vpStyleLabels[i], curViewportStyle == st ? COL_ORANGE : COL_BTN,
                    curViewportStyle == st ? 0xFF1A1B1E : Color.WHITE);
            sb.setOnClickListener(v -> {
                curViewportStyle = st;
                prefs.edit().putInt("viewport_style", st).apply();
                for (int k = 0; k < 2; k++) {
                    vpStyleBtns[k].setBackground(roundBox(k == st ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    vpStyleBtns[k].setTextColor(k == st ? 0xFF1A1B1E : Color.WHITE);
                }
                runResultAndSync(() -> NativeBridge.setViewportStyle(st));
            });
            vpStyleBtns[i] = sb;
            vpStyleRow.addView(sb, rowLp(1f));
        }
        pVp.addView(vpStyleRow);

        // --- TAB 3: EDIT / PAINT ---
        LinearLayout pEp = tabPanels[3];
        pEp.addView(sectionHeader(Strings.t("WEIGHT PAINT BRUSH", "فرشاة رسم الأوزان")));
        pEp.addView(smallLabel(Strings.t("Brush Radius", "حجم الفرشاة")));
        SeekBar wpRadBar = new SeekBar(this);
        wpRadBar.setMax(100);
        wpRadBar.setProgress(Math.round(curWpRad * 40f));
        wpRadBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser) return;
                curWpRad = 0.08f + p * 0.02f;
                final float r = curWpRad, s = curWpStr;
                final boolean sub = curWpSub;
                glView.queueEvent(() -> NativeBridge.setWeightBrush(r, s, sub));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        pEp.addView(wpRadBar);

        pEp.addView(smallLabel(Strings.t("Brush Strength", "قوة الفرشاة")));
        SeekBar wpStrBar = new SeekBar(this);
        wpStrBar.setMax(100);
        wpStrBar.setProgress(Math.round(curWpStr * 100f));
        wpStrBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (!fromUser) return;
                curWpStr = Math.max(0.05f, p / 100f);
                final float r = curWpRad, s = curWpStr;
                final boolean sub = curWpSub;
                glView.queueEvent(() -> NativeBridge.setWeightBrush(r, s, sub));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        pEp.addView(wpStrBar);

        pEp.addView(sectionHeader(Strings.t("UNDO MEMORY LIMIT", "سقف سجل التراجع (Undo)")));
        LinearLayout undoRow = new LinearLayout(this);
        for (final int cap : new int[]{10, 25, 50, 100}) {
            TextView b = chipButton(cap + "", COL_BTN, COL_CYAN);
            b.setOnClickListener(v -> {
                glView.queueEvent(() -> NativeBridge.setUndoCap(cap));
                toast("Undo cap: " + cap);
            });
            undoRow.addView(b, rowLp(1f));
        }
        pEp.addView(undoRow);

        // --- TAB 4: SYSTEM ---
        LinearLayout pSys = tabPanels[4];
        pSys.addView(sectionHeader(Strings.t("COMPUTE & DIAGNOSTICS", "الأداء والتشخيص")));
        TextView vkBtn = fullWidthButton(Strings.t("Vulkan & Compute Hardware", "معلومات عتاد Vulkan والحوسبة"), 0xFF2D3E52, COL_CYAN);
        vkBtn.setOnClickListener(v -> showVulkanInfoDialog());
        pSys.addView(vkBtn);

        TextView benchBtn = fullWidthButton(Strings.t("Run GPU vs CPU Benchmark", "قياس سرعة GPU مقابل CPU"), 0xFF3E3454, Color.WHITE);
        benchBtn.setOnClickListener(v -> runBenchmarkDialog());
        pSys.addView(benchBtn);

        TextView logBtn = fullWidthButton(Strings.t("Open Live Logs & Errors", "فتح سجل الأحداث والأخطاء"), 0xFF2B463A, 0xFF9EFFCC);
        logBtn.setOnClickListener(v -> showLogsDialog());
        pSys.addView(logBtn);

        // --- TAB 5: SAVE / LOAD ---
        LinearLayout pSl = tabPanels[5];
        pSl.addView(sectionHeader(Strings.t("STUDIO PROFILES (v7.0)", "قوالب الإعدادات الجاهزة (v7.0)")));
        String[] profNames = {
                Strings.t("Blender Classic", "كلاسيكي Blender"),
                Strings.t("Mobile 1-Hand", "هاتف (يد واحدة)"),
                Strings.t("Tablet S-Pen", "تابلت / قلم"),
                Strings.t("OLED Battery", "توفير OLED")
        };
        pSl.addView(buttonGrid(profNames, 2, pid -> {
            if (pid == 0) {
                topBarLayout = 0; topBarBg = 0; sideBarLayout = 0; sideBarBg = 0; sideBarPos = 0;
                prefs.edit().putInt("ui_theme", 0).putInt("cam_fov", 46).putBoolean("splash_enabled", true).apply();
                applyUiTheme(0);
                glView.queueRenderAction(() -> NativeBridge.setCameraFov(46f));
            } else if (pid == 1) {
                topBarLayout = 1; topBarBg = 1; sideBarLayout = 1; sideBarBg = 1; sideBarPos = 1;
                prefs.edit().putInt("ui_theme", 1).putInt("cam_fov", 52).putBoolean("splash_enabled", true).apply();
                applyUiTheme(1);
                glView.queueRenderAction(() -> NativeBridge.setCameraFov(52f));
            } else if (pid == 2) {
                topBarLayout = 1; topBarBg = 0; sideBarLayout = 0; sideBarBg = 0; sideBarPos = 0;
                prefs.edit().putInt("ui_theme", 2).putInt("cam_fov", 45).putBoolean("splash_enabled", true).apply();
                applyUiTheme(2);
                glView.queueRenderAction(() -> NativeBridge.setCameraFov(45f));
            } else {
                topBarLayout = 1; topBarBg = 2; sideBarLayout = 1; sideBarBg = 2; sideBarPos = 0;
                prefs.edit().putInt("ui_theme", 3).putInt("cam_fov", 46).putBoolean("splash_enabled", false).apply();
                applyUiTheme(3);
                glView.queueRenderAction(() -> NativeBridge.setCameraFov(46f));
            }
            prefs.edit()
                    .putInt("top_bar_layout", topBarLayout).putInt("top_bar_bg", topBarBg)
                    .putInt("side_bar_layout", sideBarLayout).putInt("side_bar_bg", sideBarBg)
                    .putInt("side_bar_pos", sideBarPos).apply();
            rebuildTopBarInPlace();
            rebuildSideBarInPlace();
            toast("Profile: " + profNames[pid]);
        }, 0xFF2B3E4E));

        pSl.addView(sectionHeader(Strings.t("PREFERENCES BACKUP", "نسخ الإعدادات")));
        TextView expPrefsBtn = fullWidthButton(Strings.t("Export prefs.json", "تصدير ملف الإعدادات prefs.json"), 0xFF2B4652, COL_CYAN);
        expPrefsBtn.setOnClickListener(v -> {
            String json = "{\n"
                    + "  \"topBarLayout\": " + topBarLayout + ",\n"
                    + "  \"topBarBg\": " + topBarBg + ",\n"
                    + "  \"sideBarLayout\": " + sideBarLayout + ",\n"
                    + "  \"sideBarBg\": " + sideBarBg + ",\n"
                    + "  \"sideBarPos\": " + sideBarPos + ",\n"
                    + "  \"uiTheme\": " + prefs.getInt("ui_theme", 0) + ",\n"
                    + "  \"camFov\": " + prefs.getInt("cam_fov", 46) + ",\n"
                    + "  \"splashEnabled\": " + prefs.getBoolean("splash_enabled", true) + "\n"
                    + "}\n";
            showSaveOrShareDialog("blender_rs_prefs.json", "application/json", json.getBytes(StandardCharsets.UTF_8));
        });
        pSl.addView(expPrefsBtn);

        TextView resetPrefsBtn = fullWidthButton(Strings.t("Reset Preferences to Defaults", "استعادة الإعدادات الافتراضية"), 0xFF5A2A2A, 0xFFFFD8D8);
        resetPrefsBtn.setOnClickListener(v -> {
            prefs.edit()
                    .putInt("top_bar_layout", 0).putInt("top_bar_bg", 0)
                    .putInt("side_bar_layout", 0).putInt("side_bar_bg", 0)
                    .putInt("side_bar_pos", 0).putInt("ui_theme", 0)
                    .putInt("cam_fov", 46).putBoolean("splash_enabled", true)
                    .apply();
            topBarLayout = 0; topBarBg = 0; sideBarLayout = 0; sideBarBg = 0; sideBarPos = 0;
            applyUiTheme(0);
            rebuildTopBarInPlace();
            rebuildSideBarInPlace();
            glView.queueRenderAction(() -> NativeBridge.setCameraFov(46f));
            toast(Strings.t("Preferences reset to defaults", "تمت استعادة الإعدادات الافتراضية"));
        });
        pSl.addView(resetPrefsBtn);

        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Preferences (v7.1.0)", "التفضيلات والإعدادات (v7.1.0)"))
                .setView(rootDlg)
                .setPositiveButton(Strings.t("AR / EN", "تبديل اللغة"), (d, w) -> toggleLanguageKeepEditor())
                .setNegativeButton(Strings.close(), null)
                .show();
    }

    /**
     * v6.7.0: Interactive Dope Sheet summary dialog synced with live animation keyframes.
     */
    private void showDopeSheetDialog() {
        glView.queueEvent(() -> {
            final String json = NativeBridge.getGraphJson();
            runOnUiThread(() -> {
                LinearLayout box = new LinearLayout(this);
                box.setOrientation(LinearLayout.VERTICAL);
                box.setPadding(dp(12), dp(8), dp(12), dp(6));

                // Action bar: +Key, Del Key, Play/Stop, Clear
                LinearLayout actRow = new LinearLayout(this);
                TextView addK = chipButton(Strings.t("+ Key", "+ مفتاح"), 0xFF2B463A, 0xFF9EFFCC);
                addK.setOnClickListener(v -> runResultAndSync(() -> NativeBridge.insertKeyframe(0)));
                TextView delK = chipButton(Strings.t("Del Key", "حذف مفتاح"), 0xFF5A2A2A, 0xFFFFD8D8);
                delK.setOnClickListener(v -> runResultAndSync(NativeBridge::deleteKeyframe));
                TextView playK = chipButton(curAnimPlaying ? Strings.t("Stop", "إيقاف") : Strings.t("Play", "تشغيل"),
                        0xFF2D4652, COL_CYAN);
                playK.setOnClickListener(v -> {
                    curAnimPlaying = !curAnimPlaying;
                    playK.setText(curAnimPlaying ? Strings.t("Stop", "إيقاف") : Strings.t("Play", "تشغيل"));
                    glView.queueEvent(() -> NativeBridge.animSetPlaying(curAnimPlaying));
                    if (curAnimPlaying) animHandler.post(animTickRunnable);
                });
                TextView clrK = chipButton(Strings.t("Clear", "مسح"), COL_BTN, Color.WHITE);
                clrK.setOnClickListener(v -> runResultAndSync(NativeBridge::animClearSelected));
                actRow.addView(addK, rowLp(1f));
                actRow.addView(delK, rowLp(1f));
                actRow.addView(playK, rowLp(1f));
                actRow.addView(clrK, rowLp(0.8f));
                box.addView(actRow);

                // Quick frame jump strip (F1..F120)
                HorizontalScrollView rulerScroll = new HorizontalScrollView(this);
                rulerScroll.setHorizontalScrollBarEnabled(false);
                LinearLayout rulerRow = new LinearLayout(this);
                rulerRow.setPadding(0, dp(6), 0, dp(6));
                for (final int f : new int[]{1, 10, 20, 30, 45, 60, 75, 90, 105, 120}) {
                    TextView fb = chipButton("F" + f, COL_BTN, COL_ORANGE);
                    fb.setOnClickListener(v -> {
                        curAnimFrame = f;
                        glView.queueRenderAction(() -> NativeBridge.animSetFrame(f));
                        toast("Frame " + f);
                    });
                    rulerRow.addView(fb);
                }
                rulerScroll.addView(rulerRow);
                box.addView(rulerScroll);

                // Live track summary from Rust animation graph JSON
                TextView tv = new TextView(this);
                tv.setTypeface(Typeface.MONOSPACE);
                tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.8f);
                tv.setTextColor(0xFFD6E4F0);
                tv.setBackground(roundBox(0xFF12151B, dp(6), 0x33FFFFFF));
                tv.setPadding(dp(8), dp(8), dp(8), dp(8));
                tv.setTextIsSelectable(true);
                StringBuilder summary = new StringBuilder();
                try {
                    org.json.JSONObject obj = new org.json.JSONObject(json == null ? "{}" : json);
                    org.json.JSONArray keys = obj.optJSONArray("keys");
                    if (keys != null && keys.length() > 0) {
                        summary.append("Keyframes (").append(keys.length()).append("):\n");
                        for (int i = 0; i < Math.min(keys.length(), 40); i++) {
                            org.json.JSONObject k = keys.optJSONObject(i);
                            if (k != null) {
                                summary.append("  ◆ F").append(k.optInt("f", k.optInt("frame", 0)))
                                        .append("  ch=").append(k.optString("ch", k.optString("channel", "?")))
                                        .append("  val=").append(String.format(Locale.ROOT, "%.2f", k.optDouble("v", k.optDouble("value", 0.0))))
                                        .append('\n');
                            }
                        }
                    } else {
                        summary.append(Strings.t(
                                "No keyframes yet. Tap [+ Key] above or use Turntable / Physics Bake.",
                                "لا توجد مفاتيح حركة بعد. اضغط [+ مفتاح] بالأعلى أو استخدم دوران 360°."));
                    }
                } catch (Throwable t) {
                    summary.append(json);
                }
                tv.setText(summary.toString());
                ScrollView sv = new ScrollView(this);
                sv.addView(tv);
                box.addView(sv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(220)));

                new AlertDialog.Builder(this)
                        .setTitle(Strings.t("Dope Sheet (v6.7.0)", "جدول الحركة Dope Sheet (v6.7.0)"))
                        .setView(box)
                        .setPositiveButton(Strings.close(), null)
                        .show();
            });
        });
    }

    /**
     * v6.9.0: Builds the compact floating Grease Pencil 2D drawing toolbar.
     */
    private LinearLayout buildGreasePencilBar() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackground(roundBox(0xE81C2028, dp(10), COL_ORANGE));
        bar.setPadding(dp(6), dp(4), dp(6), dp(4));

        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);

        final TextView frameBadge = chipButton("GP F1", 0xFF2B463A, 0xFF9EFFCC);
        row.addView(frameBadge);

        TextView prevF = chipButton("◀", COL_BTN, Color.WHITE);
        prevF.setOnClickListener(v -> {
            int f = Math.max(1, greasePencilView.getCurrentFrame() - 1);
            greasePencilView.setCurrentFrame(f);
            frameBadge.setText("GP F" + f);
        });
        row.addView(prevF);

        TextView nextF = chipButton("▶", COL_BTN, Color.WHITE);
        nextF.setOnClickListener(v -> {
            int f = greasePencilView.getCurrentFrame() + 1;
            greasePencilView.setCurrentFrame(f);
            frameBadge.setText("GP F" + f);
        });
        row.addView(nextF);

        final TextView onionBtn = chipButton(Strings.t("Onion ✓", "شفاف ✓"), 0xFF2D4652, COL_CYAN);
        onionBtn.setOnClickListener(v -> {
            boolean next = !greasePencilView.isOnionSkin();
            greasePencilView.setOnionSkin(next);
            onionBtn.setText(next ? Strings.t("Onion ✓", "شفاف ✓") : Strings.t("Onion ✕", "شفاف ✕"));
        });
        row.addView(onionBtn);

        final int[] gpColors = {0xFFFF9800, 0xFFFFFFFF, 0xFF2CE3F5, 0xFFFF5252, 0xFF4CAF50, 0xFF000000};
        final int[] gpColIdx = {0};
        final TextView colBtn = chipButton(Strings.t("Color", "لون"), gpColors[0], 0xFF141518);
        colBtn.setOnClickListener(v -> {
            gpColIdx[0] = (gpColIdx[0] + 1) % gpColors.length;
            int c = gpColors[gpColIdx[0]];
            greasePencilView.setStrokeColor(c);
            colBtn.setBackground(roundBox(c, dp(6), 0x88FFFFFF));
            colBtn.setTextColor(c == 0xFF000000 ? Color.WHITE : 0xFF141518);
        });
        row.addView(colBtn);

        TextView undoGp = chipButton(Strings.undo(), COL_BTN, Color.WHITE);
        undoGp.setOnClickListener(v -> greasePencilView.undoStroke());
        row.addView(undoGp);

        TextView clrGp = chipButton(Strings.t("Clear", "مسح"), 0xFF5A2A2A, 0xFFFFD8D8);
        clrGp.setOnClickListener(v -> greasePencilView.clearCurrentFrame());
        row.addView(clrGp);

        TextView pngGp = chipButton("PNG", 0xFF2B4652, COL_CYAN);
        pngGp.setOnClickListener(v -> {
            byte[] png = greasePencilView.exportFramePng();
            showSaveOrShareDialog("grease_pencil_F" + greasePencilView.getCurrentFrame() + ".png", "image/png", png);
        });
        row.addView(pngGp);

        TextView closeGp = chipButton("✕", COL_ORANGE, 0xFF141518);
        closeGp.setOnClickListener(v -> toggleGreasePencil());
        row.addView(closeGp);

        scroll.addView(row);
        bar.addView(scroll);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        lp.bottomMargin = dp(86);
        lp.leftMargin = dp(8);
        lp.rightMargin = dp(8);
        bar.setLayoutParams(lp);
        return bar;
    }

    private void toggleGreasePencil() {
        if (greasePencilView == null || greasePencilBar == null) return;
        boolean enable = !greasePencilView.isDrawEnabled();
        greasePencilView.setDrawEnabled(enable);
        greasePencilBar.setVisibility(enable ? View.VISIBLE : View.GONE);
        if (leftRailView != null) {
            leftRailView.setVisibility(enable ? View.GONE : View.VISIBLE);
        }
        if (enable && rightDrawer != null) {
            rightDrawer.setVisibility(View.GONE);
            if (panelToggleBtn != null && topBarLayout != 1) panelToggleBtn.setText(Strings.inspector());
            else if (panelToggleBtn != null) panelToggleBtn.setBackground(roundBox(COL_ORANGE, dp(6), 0x44FFFFFF));
        }
        recordLog("ACT", "Grease Pencil 2D -> " + (enable ? "ON" : "OFF"));
        toast(enable ? Strings.t("Grease Pencil Draw Mode ON", "تم تفعيل الرسم الحر (Grease Pencil)")
                     : Strings.t("Grease Pencil Draw Mode OFF", "تم إيقاف وضع الرسم الحر"));
    }

    /**
     * v7.0.0: Visual GeoNodes Pipeline Builder dialog (`Input -> Noise -> Scatter -> Seed -> Output`).
     */
    private void showGeoNodesBuilderDialog() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(12), dp(8), dp(12), dp(6));

        // Visual node chain banner
        TextView chain = new TextView(this);
        chain.setText("[Mesh] → [Noise Displace] → [Distribute] → [Output]");
        chain.setTextColor(COL_CYAN);
        chain.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.8f);
        chain.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        chain.setGravity(Gravity.CENTER);
        chain.setPadding(dp(8), dp(8), dp(8), dp(8));
        chain.setBackground(roundBox(0xFF142129, dp(8), 0x662CE3F5));
        box.addView(chain);

        final int[] count = {48};
        final float[] noise = {1.8f};
        final int[] seed = {42};

        final TextView cntLbl = smallLabel(Strings.t("Instance Count: 48", "عدد النسخ: 48"));
        SeekBar cntBar = new SeekBar(this);
        cntBar.setMax(120);
        cntBar.setProgress(40);
        cntBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                count[0] = 8 + p;
                cntLbl.setText(Strings.t("Instance Count: ", "عدد النسخ: ") + count[0]);
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        box.addView(cntLbl);
        box.addView(cntBar);

        final TextView noiseLbl = smallLabel(Strings.t("Noise Displace: 1.8", "إزاحة الضوضاء: 1.8"));
        SeekBar noiseBar = new SeekBar(this);
        noiseBar.setMax(40);
        noiseBar.setProgress(18);
        noiseBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                noise[0] = p / 10f;
                noiseLbl.setText(Strings.t("Noise Displace: ", "إزاحة الضوضاء: ")
                        + String.format(Locale.ROOT, "%.1f", noise[0]));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        box.addView(noiseLbl);
        box.addView(noiseBar);

        final TextView seedLbl = smallLabel(Strings.t("Random Seed: 42", "البذرة العشوائية: 42"));
        SeekBar seedBar = new SeekBar(this);
        seedBar.setMax(100);
        seedBar.setProgress(42);
        seedBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                seed[0] = Math.max(1, p);
                seedLbl.setText(Strings.t("Random Seed: ", "البذرة العشوائية: ") + seed[0]);
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        box.addView(seedLbl);
        box.addView(seedBar);

        box.addView(smallLabel(Strings.t("Quick Presets", "قوالب جاهزة")));
        String[] gnP = {Strings.t("Forest", "غابة"), Strings.t("Spiral", "حلزوني"),
                        Strings.t("Crystal", "كريستال"), Strings.t("Canyon", "وادي")};
        box.addView(buttonGrid(gnP, 4, idx -> {
            final int p = idx;
            runResultAndSync(() -> NativeBridge.runGeoNodesPreset(p));
        }, 0xFF2B463C));

        new AlertDialog.Builder(this)
                .setTitle(Strings.t("GeoNodes Builder (v7.0.0)", "محرر العقد الهندسية (v7.0.0)"))
                .setView(box)
                .setPositiveButton(Strings.t("Execute Graph", "تنفيذ الشبكة"), (d, w) ->
                        runResultAndSync(() -> NativeBridge.runGeoNodesLite(count[0], noise[0], seed[0])))
                .setNegativeButton(Strings.close(), null)
                .show();
    }

    /**
     * v7.1.0: Visual Compositor Node Chain dialog (`Render -> Bloom -> SSAO -> FXAA -> ToneMap -> Vignette -> Output`).
     */
    private void showCompositorChainDialog() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(12), dp(8), dp(12), dp(6));

        TextView chain = new TextView(this);
        chain.setText("[Render] → [Bloom] → [SSAO] → [FXAA] → [Tone] → [Vig] → [Out]");
        chain.setTextColor(0xFF9EFFCC);
        chain.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.0f);
        chain.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        chain.setGravity(Gravity.CENTER);
        chain.setPadding(dp(6), dp(8), dp(6), dp(8));
        chain.setBackground(roundBox(0xFF14241C, dp(8), 0x669EFFCC));
        box.addView(chain);

        final CheckBox cbBloom = new CheckBox(this);
        cbBloom.setText(Strings.t("Bloom Node", "عقدة التوهّج Bloom"));
        cbBloom.setTextColor(COL_TEXT);
        cbBloom.setChecked(curBloomOn);
        box.addView(cbBloom);

        final CheckBox cbSsao = new CheckBox(this);
        cbSsao.setText(Strings.t("SSAO Node", "عقدة الإطباق المحيطي SSAO"));
        cbSsao.setTextColor(COL_TEXT);
        cbSsao.setChecked(curSsaoOn);
        box.addView(cbSsao);

        final CheckBox cbFxaa = new CheckBox(this);
        cbFxaa.setText(Strings.t("FXAA Anti-Alias Node", "عقدة تنعيم الحواف FXAA"));
        cbFxaa.setTextColor(COL_TEXT);
        cbFxaa.setChecked(curFxaaOn);
        box.addView(cbFxaa);

        final CheckBox cbVig = new CheckBox(this);
        cbVig.setText(Strings.t("Vignette Node", "عقدة تعتيم الأطراف Vignette"));
        cbVig.setTextColor(COL_TEXT);
        cbVig.setChecked(curVig > 0.05f);
        box.addView(cbVig);

        final float[] exp = {curPpExp};
        final TextView expLbl = smallLabel(Strings.t("Exposure: ", "التعريض: ")
                + String.format(Locale.ROOT, "%.2f", exp[0]));
        SeekBar expBar = new SeekBar(this);
        expBar.setMax(210);
        expBar.setProgress(Math.max(0, Math.min(210, Math.round((exp[0] - 0.4f) * 100f))));
        expBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                exp[0] = 0.4f + (p / 100f);
                expLbl.setText(Strings.t("Exposure: ", "التعريض: ")
                        + String.format(Locale.ROOT, "%.2f", exp[0]));
            }
            @Override public void onStartTrackingTouch(SeekBar sb) {}
            @Override public void onStopTrackingTouch(SeekBar sb) {}
        });
        box.addView(expLbl);
        box.addView(expBar);

        final int[] tm = {curToneMap};
        String[] tmNames = {"None", "ACES", "AgX"};
        box.addView(smallLabel(Strings.t("Tone Mapping Node", "عقدة تحويل الألوان")));
        final TextView[] tmBtns = new TextView[3];
        LinearLayout tmRow = new LinearLayout(this);
        for (int i = 0; i < 3; i++) {
            final int ti = i;
            TextView b = chipButton(tmNames[i], tm[0] == ti ? COL_ORANGE : COL_BTN,
                    tm[0] == ti ? 0xFF1A1B1E : Color.WHITE);
            b.setOnClickListener(v -> {
                tm[0] = ti;
                for (int k = 0; k < 3; k++) {
                    tmBtns[k].setBackground(roundBox(k == ti ? COL_ORANGE : COL_BTN, dp(6), 0x33FFFFFF));
                    tmBtns[k].setTextColor(k == ti ? 0xFF1A1B1E : Color.WHITE);
                }
            });
            tmBtns[i] = b;
            tmRow.addView(b, rowLp(1f));
        }
        box.addView(tmRow);

        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Compositor Nodes (v7.1.0)", "عقد المعالجة اللاحقة (v7.1.0)"))
                .setView(box)
                .setPositiveButton(Strings.t("Apply Chain", "تطبيق العقد"), (d, w) -> {
                    final boolean b = cbBloom.isChecked(), s = cbSsao.isChecked(),
                            f = cbFxaa.isChecked(), vg = cbVig.isChecked();
                    final float ex = exp[0];
                    final int t = tm[0];
                    runResultAndSync(() -> NativeBridge.applyCompositorChain(b, s, f, vg, ex, t));
                })
                .setNegativeButton(Strings.close(), null)
                .show();
    }

    private final java.util.ArrayList<String> vseClips = new java.util.ArrayList<>();

    /**
     * v7.3.0: Lightweight Video Sequencer (VSE) clip timeline manager & JSON manifest exporter.
     */
    private void showVseDialog() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(12), dp(8), dp(12), dp(6));

        final TextView listTv = new TextView(this);
        listTv.setTypeface(Typeface.MONOSPACE);
        listTv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.6f);
        listTv.setTextColor(0xFFD6E4F0);
        listTv.setBackground(roundBox(0xFF12151B, dp(6), 0x33FFFFFF));
        listTv.setPadding(dp(8), dp(8), dp(8), dp(8));

        final Runnable refreshList = () -> {
            StringBuilder sb = new StringBuilder();
            if (vseClips.isEmpty()) {
                sb.append(Strings.t(
                        "Timeline is empty. Tap buttons above to add clips.",
                        "الخط الزمني فارغ. اضغط الأزرار بالأعلى لإضافة مقاطع."));
            } else {
                int totalSec = 0;
                for (int i = 0; i < vseClips.size(); i++) {
                    sb.append(i + 1).append(". ").append(vseClips.get(i)).append('\n');
                    totalSec += 3;
                }
                sb.append("\nTotal: ").append(vseClips.size()).append(" clips · ~").append(totalSec)
                        .append("s (").append(totalSec * 24).append("f @ 24fps)");
            }
            listTv.setText(sb.toString());
        };

        box.addView(smallLabel(Strings.t("Add Clip to Sequencer", "إضافة مقطع إلى الخط الزمني")));
        String[] addLabels = {
                Strings.t("+Scene Shot", "+لقطة مشهد"),
                Strings.t("+Turntable", "+دوران 360°"),
                Strings.t("+Title Card", "+بطاقة عنوان"),
                Strings.t("+Fade Trans", "+انتقال تلاشي")
        };
        String[] addTags = {
                "SCENE_SHOT  [3.0s · Cut]",
                "TURNTABLE_360 [3.0s · Cross]",
                "TITLE_CARD  [3.0s · FadeIn]",
                "TRANSITION  [FadeToBlack]"
        };
        box.addView(buttonGrid(addLabels, 2, idx -> {
            vseClips.add(addTags[idx]);
            recordLog("ACT", "VSE + " + addTags[idx]);
            refreshList.run();
        }, 0xFF2B4652));

        LinearLayout ctrlRow = new LinearLayout(this);
        TextView undoC = chipButton(Strings.t("Undo Clip", "حذف الأخير"), COL_BTN, Color.WHITE);
        undoC.setOnClickListener(v -> {
            if (!vseClips.isEmpty()) vseClips.remove(vseClips.size() - 1);
            refreshList.run();
        });
        TextView clrC = chipButton(Strings.t("Clear All", "مسح الكل"), 0xFF5A2A2A, 0xFFFFD8D8);
        clrC.setOnClickListener(v -> {
            vseClips.clear();
            refreshList.run();
        });
        ctrlRow.addView(undoC, rowLp(1f));
        ctrlRow.addView(clrC, rowLp(1f));
        box.addView(ctrlRow);

        ScrollView sv = new ScrollView(this);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(190));
        slp.topMargin = dp(6);
        sv.addView(listTv);
        box.addView(sv, slp);
        refreshList.run();

        new AlertDialog.Builder(this)
                .setTitle(Strings.t("Video Sequencer VSE (v7.3.0)", "محرر الفيديو VSE (v7.3.0)"))
                .setView(box)
                .setPositiveButton(Strings.t("Export JSON", "تصدير Timeline"), (d, w) -> {
                    StringBuilder j = new StringBuilder("{\n  \"vseVersion\": \"1.0\",\n  \"fps\": 24,\n  \"clips\": [\n");
                    for (int i = 0; i < vseClips.size(); i++) {
                        if (i > 0) j.append(",\n");
                        j.append("    \"").append(vseClips.get(i).replace("\"", "\\\"")).append("\"");
                    }
                    j.append("\n  ]\n}\n");
                    showSaveOrShareDialog("vse_timeline.json", "application/json",
                            j.toString().getBytes(StandardCharsets.UTF_8));
                })
                .setNegativeButton(Strings.close(), null)
                .show();
    }

    private void applyUiTheme(int tid) {
        int bg, border;
        if (tid == 1) {
            bg = 0xE60D111A; border = 0xFF2B3B55; // Midnight
        } else if (tid == 2) {
            bg = 0xE626323E; border = 0xFF4C6478; // Slate
        } else if (tid == 3) {
            bg = 0xF5000000; border = 0xFF222222; // OLED Black
        } else {
            bg = COL_PANEL; border = COL_PANEL_BORDER; // Dark Blender
        }
        if (rightDrawer != null) rightDrawer.setBackground(roundBox(bg, dp(12), border));
    }

    private void showVulkanInfoDialog() {
        glView.queueEvent(() -> {
            final String info = NativeBridge.probeVulkanCaps();
            runOnUiThread(() -> new AlertDialog.Builder(this)
                    .setTitle(Strings.t("Vulkan & Compute Hardware (v6.0.0)", "عتاد Vulkan والحوسبة (v6.0.0)"))
                    .setMessage(info + "\n\n" + Strings.t(
                            "Viewport rasterization stays on OpenGL ES 3.0 for universal stability. All 3 embedded SPIR-V compute kernels (SculptSmooth, PhysicsBurst, RenderVertexAO) execute on Vulkan GPU compute when available, with automatic multi-core Rust CPU fallback.",
                            "يبقى تصيير المشهد على OpenGL ES 3.0 لأقصى استقرار. تعمل الآن جميع نوى SPIR-V الثلاث (التنعيم، الفيزياء، و AO) عبر Vulkan GPU Compute عند توفره، مع تراجع تلقائي لخيوط Rust على المعالج."))
                    .setPositiveButton(Strings.t("Use GLES3", "استخدام GLES3"), (d, w) ->
                            runResultAndSync(() -> NativeBridge.setGfxBackend(0)))
                    .setNegativeButton(Strings.close(), null)
                    .show());
        });
    }

    private void runBenchmarkDialog() {
        toast(Strings.t("Running GPU vs CPU benchmark...", "جارٍ قياس سرعة GPU مقابل CPU..."));
        glView.queueEvent(() -> {
            final String report = NativeBridge.runComputeBenchmark();
            runOnUiThread(() -> new AlertDialog.Builder(this)
                    .setTitle(Strings.t("Compute Benchmark (v6.0.0)", "نتيجة قياس السرعة (v6.0.0)"))
                    .setMessage(report)
                    .setPositiveButton(Strings.close(), null)
                    .show());
        });
    }

    private android.graphics.Bitmap enhanceBitmapDenoiseSharpen(android.graphics.Bitmap src) {
        return enhanceBitmapDenoiseSharpen(src, 1.0f, 1.15f);
    }

    private android.graphics.Bitmap enhanceBitmapDenoiseSharpen(
            android.graphics.Bitmap src, float denoiseAmt, float sharpenAmt) {
        int w = src.getWidth(), h = src.getHeight();
        int[] px = new int[w * h];
        int[] out = new int[w * h];
        src.getPixels(px, 0, w, 0, 0, w, h);
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                int c = px[y * w + x];
                if (x == 0 || y == 0 || x == w - 1 || y == h - 1) {
                    out[y * w + x] = c;
                    continue;
                }
                int a = (c >>> 24) & 0xFF;
                int cr = (c >>> 16) & 0xFF, cg = (c >>> 8) & 0xFF, cb = c & 0xFF;
                float sr = 0f, sg = 0f, sb = 0f, sw = 0f;
                for (int dy = -1; dy <= 1; dy++) {
                    for (int dx = -1; dx <= 1; dx++) {
                        int n = px[(y + dy) * w + (x + dx)];
                        int nr = (n >>> 16) & 0xFF, ng = (n >>> 8) & 0xFF, nb = n & 0xFF;
                        float d2 = (nr - cr) * (nr - cr) + (ng - cg) * (ng - cg) + (nb - cb) * (nb - cb);
                        float wt = (float) Math.exp(-d2 / 1400.0);
                        sr += nr * wt;
                        sg += ng * wt;
                        sb += nb * wt;
                        sw += wt;
                    }
                }
                float dr = sr / sw, dg = sg / sw, db = sb / sw;
                float br = cr + (dr - cr) * denoiseAmt;
                float bg = cg + (dg - cg) * denoiseAmt;
                float bb = cb + (db - cb) * denoiseAmt;
                int rr = Math.max(0, Math.min(255, Math.round(br + (cr - dr) * sharpenAmt)));
                int rg = Math.max(0, Math.min(255, Math.round(bg + (cg - dg) * sharpenAmt)));
                int rb = Math.max(0, Math.min(255, Math.round(bb + (cb - db) * sharpenAmt)));
                out[y * w + x] = (a << 24) | (rr << 16) | (rg << 8) | rb;
            }
        }
        return android.graphics.Bitmap.createBitmap(out, w, h, android.graphics.Bitmap.Config.ARGB_8888);
    }

    private interface IntCallback {
        void call(int idx);
    }
}
