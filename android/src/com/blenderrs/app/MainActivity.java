package com.blenderrs.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

public class MainActivity extends Activity {
    private static final int REQ_IMPORT = 1001;
    private static final int REQ_EXPORT = 1002;

    private static final int COL_PANEL = 0xDC222428;
    private static final int COL_PANEL_BORDER = 0xFF3A3E46;
    private static final int COL_BTN = 0xFF30333A;
    private static final int COL_ORANGE = 0xFFFF8C1A;
    private static final int COL_TEXT = 0xFFECEEF2;
    private static final int COL_MUTED = 0xFF9EA5B1;
    private static final int COL_RED = 0xFFE54B4B;
    private static final int COL_GREEN = 0xFF56C956;
    private static final int COL_BLUE = 0xFF4C8DF5;

    private BlenderGLSurfaceView glView;
    private LinearLayout rightDrawer;
    private LinearLayout outlinerList;
    private TextView statusText;
    private TextView statsText;
    private TextView transformReadout;
    private TextView orthoBtn;
    private TextView gridBtn;
    private TextView undoBtn;
    private TextView redoBtn;
    private TextView panelToggleBtn;

    private TextView[] shadingBtns = new TextView[4];
    private TextView[] toolBtns = new TextView[4];
    private TextView[] axisBtns = new TextView[4];

    private SeekBar metallicBar;
    private SeekBar roughnessBar;
    private boolean updatingSliders = false;
    private float[] curColor = new float[]{0.80f, 0.80f, 0.82f};
    private float curMetallic = 0.1f;
    private float curRoughness = 0.45f;
    private String pendingExportObj = null;

    // Diff cache so Outliner views are only rebuilt when object structure or selection changes
    private String lastOutlinerSignature = "";
    private String lastShownGlError = "";

    private static final float[][] COLOR_SWATCHES = new float[][]{
            {0.80f, 0.80f, 0.82f}, // Blender Grey
            {1.00f, 0.52f, 0.12f}, // Orange
            {0.24f, 0.54f, 0.96f}, // Blue
            {0.20f, 0.78f, 0.68f}, // Teal
            {0.92f, 0.76f, 0.22f}, // Gold
            {0.90f, 0.30f, 0.34f}, // Coral
            {0.62f, 0.42f, 0.94f}, // Purple
            {0.18f, 0.19f, 0.21f}, // Obsidian
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xFF1F2023);

        // 1. Fullscreen OpenGL ES 3.0 viewport powered by Rust (RENDERMODE_WHEN_DIRTY)
        glView = new BlenderGLSurfaceView(this);
        glView.setOnInteractionFinished(this::syncState);
        root.addView(glView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));

        // 2. Top floating toolbar
        root.addView(buildTopBar());

        // 3. Left floating tool rail (Select, G, R, S + Axis lock + Frame)
        root.addView(buildLeftRail());

        // 4. Right collapsible Outliner + Add + Edit + Material drawer
        rightDrawer = buildRightDrawer();
        rightDrawer.setVisibility(View.GONE);
        FrameLayout.LayoutParams drawerLp = new FrameLayout.LayoutParams(dp(236), ViewGroup.LayoutParams.MATCH_PARENT);
        drawerLp.gravity = Gravity.END;
        drawerLp.topMargin = dp(56);
        drawerLp.bottomMargin = dp(40);
        drawerLp.rightMargin = dp(8);
        root.addView(rightDrawer, drawerLp);

        // 5. Bottom live status & telemetry bar
        root.addView(buildBottomBar());

        setContentView(root);
        applyImmersiveMode();
        handleIncomingIntent(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        handleIncomingIntent(intent);
    }

    private void handleIncomingIntent(Intent intent) {
        if (intent != null && Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null) {
            importFromUri(intent.getData());
        }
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
        glView.onPause();
        super.onPause();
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
        glView.queueRenderAction(() -> {
            glAction.run();
            final String json = NativeBridge.getStateJson();
            runOnUiThread(() -> applyStateJson(json));
        });
    }

    private View buildTopBar() {
        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        scroll.setBackground(roundBox(COL_PANEL, dp(10), COL_PANEL_BORDER));
        scroll.setPadding(dp(6), dp(4), dp(6), dp(4));

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);

        TextView brand = new TextView(this);
        brand.setText("BLENDER RS");
        brand.setTextColor(COL_ORANGE);
        brand.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        brand.setTypeface(Typeface.DEFAULT_BOLD);
        brand.setPadding(dp(8), dp(4), dp(10), dp(4));
        row.addView(brand);

        addDivider(row, true);

        // Shading modes
        String[] shadeNames = {"Wire", "Solid", "Mat", "X-Ray"};
        for (int i = 0; i < 4; i++) {
            final int mode = i;
            TextView b = chipButton(shadeNames[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> runAndSync(() -> NativeBridge.setShadingMode(mode)));
            shadingBtns[i] = b;
            row.addView(b);
        }

        addDivider(row, true);

        // Camera views
        String[] camLabels = {"Front", "Right", "Top", "Iso"};
        int[] camIds = {0, 1, 2, 5};
        for (int i = 0; i < camLabels.length; i++) {
            final int p = camIds[i];
            TextView b = chipButton(camLabels[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> glView.queueRenderAction(() -> NativeBridge.setCameraPreset(p)));
            row.addView(b);
        }

        orthoBtn = chipButton("Persp", COL_BTN, COL_TEXT);
        orthoBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleOrtho));
        row.addView(orthoBtn);

        gridBtn = chipButton("Grid", COL_BTN, COL_TEXT);
        gridBtn.setOnClickListener(v -> runAndSync(NativeBridge::toggleGrid));
        row.addView(gridBtn);

        TextView lightBtn = chipButton("Light", COL_BTN, COL_TEXT);
        lightBtn.setOnClickListener(v -> runAndSync(NativeBridge::cycleLight));
        row.addView(lightBtn);

        addDivider(row, true);

        undoBtn = chipButton("Undo", COL_BTN, COL_TEXT);
        undoBtn.setOnClickListener(v -> runAndSync(NativeBridge::undo));
        row.addView(undoBtn);

        redoBtn = chipButton("Redo", COL_BTN, COL_TEXT);
        redoBtn.setOnClickListener(v -> runAndSync(NativeBridge::redo));
        row.addView(redoBtn);

        addDivider(row, true);

        TextView importBtn = chipButton("Import", 0xFF2F486E, 0xFFFFFFFF);
        importBtn.setOnClickListener(v -> launchImportPicker());
        row.addView(importBtn);

        TextView exportBtn = chipButton("Export", 0xFF2D5944, 0xFFFFFFFF);
        exportBtn.setOnClickListener(v -> launchExportPicker());
        row.addView(exportBtn);

        panelToggleBtn = chipButton("Inspector", COL_ORANGE, 0xFF1A1B1E);
        panelToggleBtn.setTypeface(Typeface.DEFAULT_BOLD);
        panelToggleBtn.setOnClickListener(v -> {
            boolean show = rightDrawer.getVisibility() != View.VISIBLE;
            rightDrawer.setVisibility(show ? View.VISIBLE : View.GONE);
            panelToggleBtn.setText(show ? "Close" : "Inspector");
            if (show) {
                lastOutlinerSignature = "";
                syncState();
            }
        });
        row.addView(panelToggleBtn);

        scroll.addView(row);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.leftMargin = dp(8);
        lp.rightMargin = dp(8);
        lp.topMargin = dp(8);
        scroll.setLayoutParams(lp);
        return scroll;
    }

    private View buildLeftRail() {
        LinearLayout rail = new LinearLayout(this);
        rail.setOrientation(LinearLayout.VERTICAL);
        rail.setGravity(Gravity.CENTER_HORIZONTAL);
        rail.setBackground(roundBox(COL_PANEL, dp(10), COL_PANEL_BORDER));
        rail.setPadding(dp(4), dp(6), dp(4), dp(6));

        String[] tools = {"SEL", "G", "R", "S"};
        for (int i = 0; i < tools.length; i++) {
            final int mode = i;
            TextView b = railButton(tools[i], COL_BTN, COL_TEXT);
            b.setOnClickListener(v -> runAndSync(() -> NativeBridge.setToolMode(mode)));
            toolBtns[i] = b;
            rail.addView(b);
        }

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

        TextView fitBtn = railButton("FIT", 0xFF343A46, COL_TEXT);
        fitBtn.setOnClickListener(v -> glView.queueRenderAction(NativeBridge::frameAll));
        rail.addView(fitBtn);

        TextView addQuick = railButton("+", COL_ORANGE, 0xFF1A1B1E);
        addQuick.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        addQuick.setOnClickListener(v -> {
            rightDrawer.setVisibility(View.VISIBLE);
            panelToggleBtn.setText("Close");
            lastOutlinerSignature = "";
            syncState();
        });
        rail.addView(addQuick);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.START | Gravity.CENTER_VERTICAL;
        lp.leftMargin = dp(8);
        rail.setLayoutParams(lp);
        return rail;
    }

    private LinearLayout buildRightDrawer() {
        LinearLayout container = new LinearLayout(this);
        container.setOrientation(LinearLayout.VERTICAL);
        container.setBackground(roundBox(COL_PANEL, dp(12), COL_PANEL_BORDER));
        container.setPadding(dp(8), dp(8), dp(8), dp(8));

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);

        // Outliner
        content.addView(sectionHeader("OUTLINER"));
        outlinerList = new LinearLayout(this);
        outlinerList.setOrientation(LinearLayout.VERTICAL);
        content.addView(outlinerList);

        // Transform Readout
        transformReadout = new TextView(this);
        transformReadout.setTextColor(COL_MUTED);
        transformReadout.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        transformReadout.setTypeface(Typeface.MONOSPACE);
        transformReadout.setPadding(dp(4), dp(4), dp(4), dp(6));
        content.addView(transformReadout);

        // Add Primitives
        content.addView(sectionHeader("+ ADD PRIMITIVE"));
        String[] primNames = {"Cube", "UV Sphere", "Icosphere", "Cylinder", "Cone", "Torus", "Plane"};
        content.addView(buttonGrid(primNames, 2, (idx) -> runAndSync(() -> NativeBridge.addPrimitive(idx)), COL_BTN));

        // Edit / Mesh Ops
        content.addView(sectionHeader("EDIT / MESH OPS"));
        String[] editNames = {
                "Subdivide", "Smooth",
                "Mirror X", "Twist Y",
                "Shade Toggle", "Recalc Norm",
                "Flip Normals", "Center Orig",
                "Duplicate", "Reset Xform"
        };
        int[] editActions = {0, 1, 2, 9, 7, 3, 10, 11, 4, 8};
        content.addView(buttonGrid(editNames, 2, (idx) -> {
            final int act = editActions[idx];
            glView.queueRenderAction(() -> {
                final String res = NativeBridge.editAction(act);
                final String json = NativeBridge.getStateJson();
                runOnUiThread(() -> {
                    if (res != null && res.startsWith("ERR:")) {
                        showErrorDialog("Edit Action Failed", res.substring(4));
                    }
                    applyStateJson(json);
                });
            });
        }, 0xFF2D323A));

        TextView delBtn = fullWidthButton("Delete Selected", 0xFF6B2A2A, 0xFFFFD8D8);
        delBtn.setOnClickListener(v -> runAndSync(() -> NativeBridge.editAction(6)));
        content.addView(delBtn);

        // Material
        content.addView(sectionHeader("MATERIAL"));
        LinearLayout swatchRow1 = new LinearLayout(this);
        swatchRow1.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout swatchRow2 = new LinearLayout(this);
        swatchRow2.setOrientation(LinearLayout.HORIZONTAL);
        for (int i = 0; i < COLOR_SWATCHES.length; i++) {
            final float[] c = COLOR_SWATCHES[i];
            View sw = new View(this);
            int rgb = Color.rgb((int) (c[0] * 255), (int) (c[1] * 255), (int) (c[2] * 255));
            sw.setBackground(roundBox(rgb, dp(6), 0x55FFFFFF));
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(0, dp(26), 1f);
            slp.setMargins(dp(3), dp(3), dp(3), dp(3));
            sw.setLayoutParams(slp);
            sw.setOnClickListener(v -> {
                curColor = new float[]{c[0], c[1], c[2]};
                pushMaterial(true);
            });
            if (i < 4) swatchRow1.addView(sw);
            else swatchRow2.addView(sw);
        }
        content.addView(swatchRow1);
        content.addView(swatchRow2);

        content.addView(smallLabel("Metallic"));
        metallicBar = new SeekBar(this);
        metallicBar.setMax(100);
        metallicBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onStartTrackingTouch(SeekBar seekBar) {
                if (!updatingSliders) {
                    glView.queueEvent(NativeBridge::pushMaterialUndo);
                }
            }
            @Override
            public void onProgressChanged(SeekBar seekBar, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curMetallic = p / 100f;
                    pushMaterial(false);
                }
            }
            @Override public void onStopTrackingTouch(SeekBar seekBar) { syncState(); }
        });
        content.addView(metallicBar);

        content.addView(smallLabel("Roughness"));
        roughnessBar = new SeekBar(this);
        roughnessBar.setMax(100);
        roughnessBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onStartTrackingTouch(SeekBar seekBar) {
                if (!updatingSliders) {
                    glView.queueEvent(NativeBridge::pushMaterialUndo);
                }
            }
            @Override
            public void onProgressChanged(SeekBar seekBar, int p, boolean fromUser) {
                if (!updatingSliders && fromUser) {
                    curRoughness = Math.max(0.05f, p / 100f);
                    pushMaterial(false);
                }
            }
            @Override public void onStopTrackingTouch(SeekBar seekBar) { syncState(); }
        });
        content.addView(roughnessBar);

        scroll.addView(content);
        container.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
        ));
        return container;
    }

    private View buildBottomBar() {
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackground(roundBox(COL_PANEL, dp(8), COL_PANEL_BORDER));
        bar.setPadding(dp(10), dp(4), dp(10), dp(4));

        statsText = new TextView(this);
        statsText.setTextColor(COL_TEXT);
        statsText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        statsText.setTypeface(Typeface.MONOSPACE);
        bar.addView(statsText, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        statusText = new TextView(this);
        statusText.setTextColor(COL_ORANGE);
        statusText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        statusText.setSingleLine(true);
        bar.addView(statusText);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.BOTTOM;
        lp.leftMargin = dp(8);
        lp.rightMargin = dp(8);
        lp.bottomMargin = dp(6);
        bar.setLayoutParams(lp);
        return bar;
    }

    private void pushMaterial(boolean recordUndo) {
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
            int shading = s.optInt("shading", 1);
            int tool = s.optInt("tool", 1);
            int axis = s.optInt("axis", 0);
            boolean ortho = s.optBoolean("ortho", false);
            boolean grid = s.optBoolean("grid", true);
            boolean canUndo = s.optBoolean("canUndo", false);
            boolean canRedo = s.optBoolean("canRedo", false);
            int verts = s.optInt("verts", 0);
            int tris = s.optInt("tris", 0);
            int count = s.optInt("count", 0);
            int fps = s.optInt("fps", 60);
            String selName = s.optString("selName", "None");
            String status = s.optString("status", "");

            statsText.setText(String.format(Locale.US,
                    "Obj:%d  Verts:%d  Tris:%d  [%s]  %d FPS",
                    count, verts, tris, selName.isEmpty() ? "-" : selName, fps));
            statusText.setText(status);

            if (status.startsWith("GL Error:") && !status.equals(lastShownGlError)) {
                lastShownGlError = status;
                showErrorDialog("OpenGL ES Error", status);
            }

            for (int i = 0; i < 4; i++) {
                highlightChip(shadingBtns[i], i == shading);
                highlightChip(toolBtns[i], i == tool);
            }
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

            orthoBtn.setText(ortho ? "Ortho" : "Persp");
            highlightChip(orthoBtn, ortho);
            highlightChip(gridBtn, grid);
            undoBtn.setAlpha(canUndo ? 1.0f : 0.42f);
            redoBtn.setAlpha(canRedo ? 1.0f : 0.42f);

            // Update drawer details only when visible
            if (rightDrawer.getVisibility() == View.VISIBLE) {
                JSONArray pos = s.optJSONArray("pos");
                JSONArray rot = s.optJSONArray("rot");
                JSONArray scale = s.optJSONArray("scale");
                if (pos != null && rot != null && scale != null) {
                    transformReadout.setText(String.format(Locale.US,
                            "Loc: %.2f  %.2f  %.2f\nRot: %.0f°  %.0f°  %.0f°\nScl: %.2f  %.2f  %.2f",
                            pos.optDouble(0), pos.optDouble(1), pos.optDouble(2),
                            rot.optDouble(0), rot.optDouble(1), rot.optDouble(2),
                            scale.optDouble(0), scale.optDouble(1), scale.optDouble(2)));
                }

                JSONArray col = s.optJSONArray("color");
                if (col != null && col.length() >= 3) {
                    curColor = new float[]{
                            (float) col.optDouble(0), (float) col.optDouble(1), (float) col.optDouble(2)
                    };
                }
                curMetallic = (float) s.optDouble("metallic", 0.1);
                curRoughness = (float) s.optDouble("roughness", 0.45);
                updatingSliders = true;
                metallicBar.setProgress((int) (curMetallic * 100));
                roughnessBar.setProgress((int) (curRoughness * 100));
                updatingSliders = false;

                int selId = s.optInt("selId", -1);
                JSONArray objs = s.optJSONArray("objects");
                String sig = selId + "|" + (objs == null ? "" : objs.toString());
                if (!sig.equals(lastOutlinerSignature)) {
                    lastOutlinerSignature = sig;
                    outlinerList.removeAllViews();
                    if (objs != null) {
                        for (int i = 0; i < objs.length(); i++) {
                            JSONObject o = objs.getJSONObject(i);
                            int oid = o.optInt("id");
                            String oname = o.optString("name");
                            boolean vis = o.optBoolean("vis", true);
                            int otris = o.optInt("tris", 0);
                            outlinerList.addView(buildOutlinerRow(oid, oname, vis, otris, oid == selId));
                        }
                    }
                }
            }
        } catch (Exception ignored) {
        }
    }

    private View buildOutlinerRow(int id, String name, boolean visible, int tris, boolean selected) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(6), dp(5), dp(6), dp(5));
        row.setBackground(roundBox(selected ? 0xFF4B3520 : 0xFF2B2E34, dp(6), selected ? COL_ORANGE : 0x22FFFFFF));
        LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rlp.bottomMargin = dp(3);
        row.setLayoutParams(rlp);

        TextView label = new TextView(this);
        label.setText(String.format(Locale.US, "%s  (%dt)", name, tris));
        label.setTextColor(selected ? COL_ORANGE : (visible ? COL_TEXT : COL_MUTED));
        label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f);
        label.setSingleLine(true);
        label.setOnClickListener(v -> runAndSync(() -> NativeBridge.selectObject(id)));
        row.addView(label, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView eye = new TextView(this);
        eye.setText(visible ? "ON" : "OFF");
        eye.setTextColor(visible ? COL_GREEN : COL_MUTED);
        eye.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10);
        eye.setPadding(dp(6), dp(2), dp(6), dp(2));
        eye.setOnClickListener(v -> runAndSync(() -> NativeBridge.toggleVisibility(id)));
        row.addView(eye);
        return row;
    }

    private void launchImportPicker() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, REQ_IMPORT);
    }

    private void launchExportPicker() {
        glView.queueEvent(() -> {
            final String obj = NativeBridge.exportObj();
            runOnUiThread(() -> {
                pendingExportObj = obj;
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("text/plain");
                intent.putExtra(Intent.EXTRA_TITLE, "blender_rs_scene.obj");
                startActivityForResult(intent, REQ_EXPORT);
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
            importFromUri(uri);
        } else if (requestCode == REQ_EXPORT && pendingExportObj != null) {
            try (OutputStream os = getContentResolver().openOutputStream(uri)) {
                if (os != null) {
                    os.write(pendingExportObj.getBytes(StandardCharsets.UTF_8));
                    os.flush();
                    toast("Exported OBJ successfully");
                }
            } catch (Exception e) {
                showErrorDialog("Export Failed", String.valueOf(e.getMessage()));
            } finally {
                pendingExportObj = null;
            }
        }
    }

    private void importFromUri(Uri uri) {
        final String fileName = resolveFileName(uri);
        new Thread(() -> {
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is == null) throw new Exception("Unable to open stream");
                ByteArrayOutputStream bos = new ByteArrayOutputStream();
                byte[] buf = new byte[16384];
                int n;
                while ((n = is.read(buf)) >= 0) {
                    bos.write(buf, 0, n);
                    if (bos.size() > 64 * 1024 * 1024) {
                        throw new Exception("File too large (>64 MB)");
                    }
                }
                final byte[] bytes = bos.toByteArray();
                glView.queueRenderAction(() -> {
                    final String res = NativeBridge.importFile(fileName, bytes);
                    final String json = NativeBridge.getStateJson();
                    runOnUiThread(() -> {
                        if (res != null && res.startsWith("ERR:")) {
                            showErrorDialog("Import Failed", res.substring(4));
                        } else {
                            toast(res);
                        }
                        applyStateJson(json);
                    });
                });
            } catch (Exception e) {
                runOnUiThread(() -> showErrorDialog("Import Failed", String.valueOf(e.getMessage())));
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

    private void showErrorDialog(String title, String message) {
        if (isFinishing() || isDestroyed()) return;
        new AlertDialog.Builder(this)
                .setTitle(title)
                .setMessage(message)
                .setPositiveButton("OK", null)
                .show();
    }

    private void highlightChip(TextView v, boolean active) {
        if (v == null) return;
        v.setBackground(roundBox(active ? COL_ORANGE : COL_BTN, dp(6), active ? 0xFFFFB266 : 0x22FFFFFF));
        v.setTextColor(active ? 0xFF141518 : COL_TEXT);
    }

    private TextView chipButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        tv.setPadding(dp(10), dp(6), dp(10), dp(6));
        tv.setBackground(roundBox(bg, dp(6), 0x22FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.rightMargin = dp(4);
        tv.setLayoutParams(lp);
        return tv;
    }

    private TextView railButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setGravity(Gravity.CENTER);
        tv.setBackground(roundBox(bg, dp(6), 0x33FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(42), dp(36));
        lp.bottomMargin = dp(4);
        tv.setLayoutParams(lp);
        return tv;
    }

    private TextView fullWidthButton(String text, int bg, int fg) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(fg);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        tv.setGravity(Gravity.CENTER);
        tv.setPadding(dp(6), dp(7), dp(6), dp(7));
        tv.setBackground(roundBox(bg, dp(6), 0x33FFFFFF));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(3);
        lp.bottomMargin = dp(4);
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
            tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
            tv.setGravity(Gravity.CENTER);
            tv.setPadding(dp(4), dp(7), dp(4), dp(7));
            tv.setBackground(roundBox(bg, dp(6), 0x22FFFFFF));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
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
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setPadding(dp(2), dp(8), dp(2), dp(4));
        return tv;
    }

    private TextView smallLabel(String text) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextColor(COL_MUTED);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f);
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
            lp.leftMargin = dp(4);
            lp.rightMargin = dp(6);
        } else {
            lp.topMargin = dp(3);
            lp.bottomMargin = dp(6);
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

    private void toast(String msg) {
        if (msg != null && !msg.isEmpty()) {
            Toast.makeText(this, msg, Toast.LENGTH_SHORT).show();
        }
    }

    private interface IntCallback {
        void call(int idx);
    }
}
