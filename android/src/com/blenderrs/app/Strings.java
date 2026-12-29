package com.blenderrs.app;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.Locale;

public final class Strings {
    private static final String PREFS = "blender_rs_prefs";
    private static final String KEY_LANG = "ui_lang";

    private static boolean arabic = false;

    private Strings() {}

    public static void load(Context ctx) {
        SharedPreferences p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        String saved = p.getString(KEY_LANG, null);
        if (saved == null) {
            arabic = "ar".equals(Locale.getDefault().getLanguage());
        } else {
            arabic = "ar".equals(saved);
        }
    }

    public static boolean isArabic() {
        return arabic;
    }

    public static void toggle(Context ctx) {
        arabic = !arabic;
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                .edit()
                .putString(KEY_LANG, arabic ? "ar" : "en")
                .apply();
    }

    public static String t(String en, String ar) {
        return arabic ? ar : en;
    }

    public static String shadeWire() { return t("Wire", "سلكي"); }
    public static String shadeSolid() { return t("Solid", "صلب"); }
    public static String shadeMat() { return t("Mat", "خامة"); }
    public static String shadeXRay() { return t("X-Ray", "أشعة"); }

    public static String camFront() { return t("Front", "أمام"); }
    public static String camRight() { return t("Right", "يمين"); }
    public static String camTop() { return t("Top", "أعلى"); }
    public static String camIso() { return t("Iso", "مائل"); }
    public static String persp() { return t("Persp", "منظوري"); }
    public static String ortho() { return t("Ortho", "متوازي"); }
    public static String grid() { return t("Grid", "شبكة"); }
    public static String light() { return t("Light", "إضاءة"); }
    public static String snap() { return t("Snap", "التقاط"); }
    public static String worldSpace() { return t("World", "عالمي"); }
    public static String localSpace() { return t("Local", "محلي"); }
    public static String undo() { return t("Undo", "تراجع"); }
    public static String redo() { return t("Redo", "إعادة"); }
    public static String saveBrs() { return t("Save", "حفظ"); }
    public static String openBrs() { return t("Open", "فتح"); }
    public static String imp() { return t("Import", "استيراد"); }
    public static String exp() { return t("Export", "تصدير"); }
    public static String inspector() { return t("Inspector", "المفتش"); }
    public static String close() { return t("Close", "إغلاق"); }
    public static String langChip() { return arabic ? "EN" : "عربي"; }

    public static String secOutliner() { return t("OUTLINER", "المشهد والعناصر"); }
    public static String secTransform() { return t("TRANSFORM & HIERARCHY", "التحويل والتسلسل"); }
    public static String secCursorClip() { return t("CURSOR · CLIPBOARD · MEASURE", "المؤشر · الحافظة · القياس"); }
    public static String secAdd() { return t("+ ADD PRIMITIVE", "+ إضافة شكل"); }
    public static String secEdit() { return t("EDIT / MESH OPS", "عمليات الشبكة"); }
    public static String secMaterial() { return t("MATERIAL", "الخامة"); }

    public static String searchHint() { return t("Search objects...", "بحث في الكائنات..."); }
    public static String filterAll() { return t("All", "الكل"); }
    public static String filterVis() { return t("Vis", "مرئي"); }
    public static String filterSel() { return t("Sel", "محدد"); }
    public static String selAll() { return t("All", "تحديد الكل"); }
    public static String selNone() { return t("None", "إلغاء"); }
    public static String selInv() { return t("Invert", "عكس"); }
    public static String addCollection() { return t("+ Collection", "+ مجموعة"); }
    public static String moveSelHere() { return t("+Sel", "+نقل"); }

    public static String editXyz() { return t("Edit XYZ", "تعديل الأرقام"); }
    public static String applyXform() { return t("Apply Xform", "تطبيق التحويل"); }
    public static String parentToActive() { return t("Parent→Act", "ربط بالأصل"); }
    public static String clearParent() { return t("Unparent", "فك الربط"); }
    public static String snapSetup() { return t("Snap Setup", "إعداد الالتقاط"); }

    public static String copy() { return t("Copy", "نسخ"); }
    public static String paste() { return t("Paste", "لصق"); }
    public static String dup() { return t("Duplicate", "تكرار"); }
    public static String instDup() { return t("Instance", "نسخة مرجعية"); }
    public static String unlinkMesh() { return t("Unlink", "فصل الشبكة"); }
    public static String origGeom() { return t("Orig→Geom", "الأصل→المركز"); }
    public static String origCur() { return t("Orig→Cur", "الأصل→المؤشر"); }
    public static String origFloor() { return t("Orig→Floor", "الأصل→الأرض"); }
    public static String selToCur() { return t("Sel→Cur", "المحدد→المؤشر"); }
    public static String curToZero() { return t("Cur→0", "المؤشر→0"); }
    public static String curToSel() { return t("Cur→Sel", "المؤشر→المحدد"); }
    public static String measureSel() { return t("Measure Sel", "قياس المحدد"); }
    public static String clearMsr() { return t("Clear Msr", "مسح القياس"); }
    public static String deleteSelected() { return t("Delete Selected", "حذف المحدد"); }

    public static String metallic() { return t("Metallic", "المعدنية"); }
    public static String roughness() { return t("Roughness", "الخشونة"); }

    public static String[] primNames() {
        return arabic
                ? new String[]{"مكعب", "كرة UV", "كرة أيكو", "أسطوانة", "مخروط", "حلقة", "مستوى"}
                : new String[]{"Cube", "UV Sphere", "Icosphere", "Cylinder", "Cone", "Torus", "Plane"};
    }

    public static String[] editNames() {
        return arabic
                ? new String[]{
                    "تقسيم", "تنعيم",
                    "عكس X", "التواء Y",
                    "تبديل التظليل", "إعادة عمودية",
                    "قلب الوجوه", "توسيط الأصل",
                    "تكرار", "إعادة ضبط"
                }
                : new String[]{
                    "Subdivide", "Smooth",
                    "Mirror X", "Twist Y",
                    "Shade Toggle", "Recalc Norm",
                    "Flip Normals", "Center Orig",
                    "Duplicate", "Reset Xform"
                };
    }

    public static String[] pieLabels() {
        return arabic
                ? new String[]{"تظليل", "+ مكعب", "عالمي/محلي", "تكرار", "تركيز", "مؤشر هنا", "التقاط", "قياس"}
                : new String[]{"Shade", "+ Cube", "Space", "Duplicate", "Frame", "Cursor Here", "Snap", "Measure"};
    }

    public static String ok() { return t("OK", "موافق"); }
    public static String cancel() { return t("Cancel", "إلغاء"); }
    public static String save() { return t("Save", "حفظ"); }
    public static String delete() { return t("Delete", "حذف"); }
    public static String restore() { return t("Restore", "استعادة"); }
    public static String discard() { return t("Discard", "تجاهل"); }

    public static String recoveryTitle() { return t("Recover Unsaved Work", "استعادة العمل غير المحفوظ"); }
    public static String recoveryMsg() {
        return t("An autosaved .brs project was found from your last session. Restore it?",
                "تم العثور على مشروع محفوظ تلقائياً (.brs) من الجلسة السابقة. هل تريد استعادته؟");
    }
    public static String errTitle() { return t("Error", "خطأ"); }

    // --- Phase 3 (v0.4) & Phase 4 (v0.5) ---
    public static String modeObj() { return t("OBJ", "كائن"); }
    public static String modeEdit() { return t("EDIT", "تعديل"); }
    public static String secEditMode() { return t("EDIT MODE (BMESH)", "وضع التعديل (BMesh)"); }
    public static String secAdvanced() { return t("BOOLEANS · CURVES · GEN", "بولي · منحنيات · توليد"); }
    public static String secCurveActive() { return t("ACTIVE CURVE", "المنحنى النشط"); }
    public static String propEdit() { return t("Proportional", "التحرير التناسبي"); }
    public static String[] falloffNames() {
        return arabic
                ? new String[]{"ناعم", "كروي", "حاد", "خطي"}
                : new String[]{"Smooth", "Sphere", "Sharp", "Linear"};
    }
    public static String[] bmeshSelectNames() {
        return arabic
                ? new String[]{"الكل", "لا شيء", "عكس", "متصل", "حلقة حواف", "شريط حواف"}
                : new String[]{"All", "None", "Invert", "Linked", "Loop", "Ring"};
    }
    public static String[] bmeshOpNames() {
        return arabic
                ? new String[]{
                    "بثق", "بثق عمودي",
                    "إدراج وجه", "شطف",
                    "قطع حلقي", "دمج بالمركز",
                    "دمج قريب", "إذابة وجوه",
                    "ملء وجه", "جسر حلقات",
                    "حذف عنصر", "تثليث",
                    "تربيع", "فحص السطح"
                }
                : new String[]{
                    "Extrude", "Ext Normal",
                    "Inset", "Bevel",
                    "Loop Cut", "Merge Ctr",
                    "Merge Dist", "Dissolve",
                    "Fill Face", "Bridge",
                    "Del Elem", "Triangulate",
                    "Quadrangulate", "Manifold"
                };
    }
    public static String[] boolNames() {
        return arabic
                ? new String[]{"اتحاد", "طرح", "تقاطع"}
                : new String[]{"Union", "Diff", "Intersect"};
    }
    public static String[] curveNames() {
        return arabic
                ? new String[]{"بيزييه", "مسار", "دائرة"}
                : new String[]{"Bézier", "Path", "Circle"};
    }
    public static String curveToMesh() { return t("Curve→Mesh", "تحويل لشبكة"); }
    public static String curveClosed() { return t("Closed", "مغلق"); }
    public static String text3dBtn() { return t("3D Text", "نص ثلاثي"); }
    public static String spinLatheBtn() { return t("Spin/Lathe", "تدوير/مخرطة"); }
    public static String[] procNames() {
        return arabic
                ? new String[]{"ترس", "أنبوب", "درج", "قوس", "تضاريس", "سوزان"}
                : new String[]{"Gear", "Pipe", "Stairs", "Arch", "Terrain", "Suzanne"};
    }
    public static String text3dHint() { return t("ASCII A-Z 0-9 -+!_/", "أحرف لاتينية A-Z 0-9"); }
    public static String apply() { return t("Apply", "تطبيق"); }

    // --- Phase 5 (v0.6) & Phase 6 (v0.7) ---
    public static String modeSculpt() { return t("SCL", "نحت"); }
    public static String shadeClay() { return t("Clay", "طين"); }
    public static String shadeChrome() { return t("Chrome", "كروم"); }
    public static String secModifiers() { return t("MODIFIER STACK", "مكدس المُعدّلات"); }
    public static String applyAllMods() { return t("Apply All Mods", "تطبيق كل المُعدّلات"); }
    public static String[] modNames() {
        return arabic
                ? new String[]{
                    "مرآة", "تنعيم سطحي", "سماكة",
                    "مصفوفة", "شطف", "تقليص QEM",
                    "إزاحة", "تشويه", "إعادة شبكة",
                    "تثليث", "عمودية موزونة"
                }
                : new String[]{
                    "Mirror", "Subsurf", "Solidify",
                    "Array", "Bevel", "Decimate",
                    "Displace", "Deform", "Remesh",
                    "Triangulate", "W.Normal"
                };
    }

    public static String secSculpt() { return t("SCULPT MODE (BVH)", "وضع النحت (BVH)"); }
    public static String[] brushNames() {
        return arabic
                ? new String[]{
                    "رسم", "شرائح طين", "سحب",
                    "خطاف", "تنعيم", "نفخ",
                    "قرص", "تسطيح", "ثلم",
                    "كشط", "قناع", "مجموعة"
                }
                : new String[]{
                    "Draw", "Clay", "Grab",
                    "Snake", "Smooth", "Inflate",
                    "Pinch", "Flatten", "Crease",
                    "Scrape", "Mask", "FaceSet"
                };
    }
    public static String brushRadius() { return t("Radius", "نصف القطر"); }
    public static String brushStrength() { return t("Strength", "القوة"); }
    public static String sculptInvert() { return t("Invert (-)", "عكس (-)"); }
    public static String sculptDyntopo() { return t("Dyntopo", "دينتوبو"); }
    public static String sculptPressure() { return t("Stylus Pressure", "ضغط القلم"); }
    public static String sculptPalm() { return t("Palm Reject", "رفض راحة اليد"); }
    public static String voxelRemesh() { return t("Voxel Remesh", "إعادة تشكيل فوكسل"); }
    public static String[] maskActions() {
        return arabic
                ? new String[]{"مسح قناع", "عكس قناع", "تنعيم قناع", "مجموعة +"}
                : new String[]{"Clr Mask", "Inv Mask", "Sm Mask", "Set +"};
    }

    // --- Phase 7 (v0.8) & Phase 8 (v0.9) ---
    public static String modeVertexPaint() { return t("VPT", "تلوين ن"); }
    public static String modeTexPaint() { return t("TPT", "تلوين ص"); }
    public static String uvBtn() { return t("UV", "UV"); }
    public static String secUv() { return t("UV UNWRAP & CHANNELS", "فك الإكساء والقنوات"); }
    public static String secPaint() { return t("PAINT & BAKE", "التلوين والخبز"); }
    public static String[] uvMethods() {
        return arabic
                ? new String[]{"مستوٍ", "صندوق", "أسطواني", "كروي", "ذكي", "بالدرزات"}
                : new String[]{"Planar", "Box", "Cyl", "Sphere", "Smart", "Seam"};
    }
    public static String uvPack() { return t("Pack", "ترتيب"); }
    public static String uvChecker() { return t("Checker", "شطرنجي"); }
    public static String markSeam() { return t("Mark Seam", "تحديد درزة"); }
    public static String clearSeam() { return t("Clear Seam", "مسح درزة"); }
    public static String addUvMap() { return t("+ UVMap", "+ قناة UV"); }
    public static String nextUvMap() { return t("Next UV", "القناة التالية"); }
    public static String[] paintTools() {
        return arabic
                ? new String[]{"فرشاة", "تمويه", "لطخ", "قطارة", "تعبئة"}
                : new String[]{"Brush", "Blur", "Smear", "Pick", "Fill"};
    }
    public static String[] blendModes() {
        return arabic
                ? new String[]{"مزج", "جمع", "ضرب", "مسح"}
                : new String[]{"Mix", "Add", "Mul", "Erase"};
    }
    public static String[] alphaModes() {
        return arabic
                ? new String[]{"ناعم", "حاد", "مربع", "ضوضاء"}
                : new String[]{"Soft", "Hard", "Box", "Noise"};
    }
    public static String[] bakeModes() {
        return arabic
                ? new String[]{"خبز AO", "خبز Normal", "خبز Cavity"}
                : new String[]{"Bake AO", "Bake Norm", "Bake Cav"};
    }

    // --- Phase 9 (v1.0) & Phase 10 (v1.1) ---
    public static String shdBtn() { return t("SHD", "عقد"); }
    public static String secPbr() { return t("PBR & SHADER NODES", "خامات PBR والعقد"); }
    public static String secLightsEnv() { return t("LIGHTS, IBL & FX", "الإضاءة والبيئة والمؤثرات"); }
    public static String[] matPresets() {
        return arabic
                ? new String[]{"معدن", "خشب", "زجاج", "بلاستيك", "خرسانة", "طين", "رخام", "قماش"}
                : new String[]{"Metal", "Wood", "Glass", "Plastic", "Concrete", "Clay", "Marble", "Fabric"};
    }
    public static String[] pbrProcNames() {
        return arabic
                ? new String[]{"بلا", "ضوضاء", "فورونوي", "شطرنج", "تدرج", "طوب", "موجة"}
                : new String[]{"None", "Noise", "Voronoi", "Checker", "Grad", "Brick", "Wave"};
    }
    public static String[] pbrAlphaModes() {
        return arabic
                ? new String[]{"معتم", "قص", "شفاف"}
                : new String[]{"Opaque", "Clip", "Blend"};
    }
    public static String[] shaderPresets() {
        return arabic
                ? new String[]{"قياسي", "ذهب كرتون", "حمم", "رخام", "نيون", "صدأ"}
                : new String[]{"PBR", "Gold", "Lava", "Marble", "Neon", "Rust"};
    }
    public static String[] lightKinds() {
        return arabic
                ? new String[]{"شمس", "نقطي", "بقعة", "مساحة"}
                : new String[]{"Sun", "Point", "Spot", "Area"};
    }
    public static String[] envModes() {
        return arabic
                ? new String[]{"استوديو", "سماء", "HDRI", "شفاف"}
                : new String[]{"Studio", "Sky", "HDRI", "Alpha"};
    }
    public static String[] toneModes() {
        return arabic
                ? new String[]{"بلا", "ACES", "AgX"}
                : new String[]{"Off", "ACES", "AgX"};
    }
    public static String importBaseTex() { return t("Tex PNG/JPG", "صورة PNG/JPG"); }
    public static String importNormTex() { return t("Normal Map", "خريطة Normal"); }
    public static String importHdr() { return t("Import .hdr", "استيراد HDR"); }
    public static String emissionStr() { return t("Emission", "التوهج"); }
    public static String alphaLabel() { return t("Alpha", "الشفافية"); }
    public static String normStrLabel() { return t("Bump/Norm", "البروز"); }
    public static String sunElevLabel() { return t("Sun Elev", "ارتفاع الشمس"); }
    public static String sunAzimLabel() { return t("Sun Azim", "زاوية الشمس"); }
    public static String exposureLabel() { return t("Exposure", "التعريض"); }
    public static String shadowCatcher() { return t("Shadow Catcher", "ملتقط الظل"); }

    // --- Phase 11 (v1.2) Asset I/O & 3D Print ---
    public static String secAssetIo() { return t("ASSET I/O & 3D PRINT", "التصدير والطباعة ثلاثية الأبعاد"); }
    public static String exportDialogBtn() { return t("Export...", "تصدير متقدم..."); }
    public static String shareBtn() { return t("Share", "مشاركة"); }
    public static String importFolderBtn() { return t("glTF Folder", "مجلد glTF"); }
    public static String printCheckBtn() { return t("3D Print Check", "فحص الطباعة 3D"); }
    public static String selectedOnly() { return t("Selected Only", "المحدد فقط"); }
    public static String applyMods() { return t("Apply Modifiers", "تطبيق المعدلات"); }
    public static String zUpAxis() { return t("Z-Up Axis", "محور Z للأعلى"); }
    public static String exportSave() { return t("Save File", "حفظ ملف"); }

    // --- Phase 12 (v1.3) Rigging & Skinning ---
    public static String secRig() { return t("RIGGING & SKINNING", "العظام والربط الهيكلي"); }
    public static String addArmature() { return t("+ Armature", "+ هيكل عظمي"); }
    public static String addBone() { return t("+ Bone", "+ عظمة"); }
    public static String delBone() { return t("- Bone", "- عظمة"); }
    public static String autoWeights() { return t("Auto Weights", "أوزان تلقائية"); }
    public static String weightPaint() { return t("Weight Paint", "رسم الأوزان"); }
    public static String wpSub() { return t("Subtract", "طرح"); }
    public static String normWeights() { return t("Normalize", "تطبيع"); }
    public static String xrayBones() { return t("X-Ray Bones", "أشعة سينية للعظام"); }
    public static String restPose() { return t("Rest Pose", "وضع الراحة"); }
    public static String solveIk() { return t("IK → Cursor", "IK إلى المؤشر"); }
    public static String savePose() { return t("Save Pose", "حفظ الوضعية"); }

    // --- Phase 13 (v1.4) Animation & Cameras ---
    public static String secAnimCam() { return t("CAMERA & ANIMATION", "الكاميرا والرسوم المتحركة"); }
    public static String addCamera() { return t("+ Camera", "+ كاميرا"); }
    public static String camView() { return t("Cam View", "منظور الكاميرا"); }
    public static String nextCam() { return t("Next Cam", "الكاميرا التالية"); }
    public static String safeFrames() { return t("Safe Frames", "إطارات الأمان"); }
    public static String keyLocRot() { return t("Key LRS", "مفتاح LRS"); }
    public static String keyBone() { return t("Key Bone", "مفتاح عظمة"); }
    public static String delKey() { return t("Del Key", "حذف مفتاح"); }
    public static String graphBtn() { return t("CRV", "منحنى"); }
    public static String autoKey() { return t("Auto", "تلقائي"); }
    public static String loopLbl() { return t("Loop", "تكرار"); }
    public static String[] interpNames() {
        return arabic
                ? new String[]{"ثابت", "خطي", "بيزير", "ناعم"}
                : new String[]{"Const", "Lin", "Bez", "Ease"};
    }

    // --- Phase 14 (v1.5) Simulation & Procedural ---
    public static String secSimProc() { return t("SIMULATION & PROCEDURAL", "المحاكاة والتوليد الإجرائي"); }
    public static String terrainBtn() { return t("+ Terrain", "+ تضاريس"); }
    public static String geoNodesBtn() { return t("GeoNodes", "عقد إجرائية"); }
    public static String scatterBtn() { return t("Scatter", "توزيع عشوائي"); }
    public static String terrainBrushBtn() { return t("Sculpt Terrain", "تعديل التضاريس"); }
    public static String addRigidBtn() { return t("+ Rigid Body", "+ جسم صلب"); }
    public static String stepSimBtn() { return t("Step Sim", "خطوة محاكاة"); }
    public static String bakeKeysBtn() { return t("Bake Keys", "خبز مفاتيح"); }
    public static String addClothBtn() { return t("+ Cloth", "+ قماش"); }
    public static String stepClothBtn() { return t("Step Cloth", "خطوة قماش"); }

    // --- Phase 15 (v1.6) Render & Desktop Bridge ---
    public static String secRenderBridge() { return t("PATH TRACER & BRIDGE", "التصيير المتقدم والجسر"); }
    public static String pathTraceBtn() { return t("Path Trace PNG", "تصيير Path Trace"); }
    public static String pathTraceAlphaBtn() { return t("PT Transparent", "تصيير شفاف"); }
    public static String sendBridgeBtn() { return t("Send to Blender", "إرسال إلى Blender"); }

    // --- Phase 16 (v2.0) Ecosystem, Assets, Scripts, Profiler & Tablet ---
    public static String secV2() { return t("ASSETS, SCRIPTS & PROFILER", "الأصول والسكربتات والأداء"); }
    public static String scriptBtn() { return t("Run Script...", "تشغيل سكربت..."); }
    public static String profilerBtn() { return t("Profiler HUD", "لوحة الأداء"); }
    public static String[] assetNames() {
        return arabic
                ? new String[]{"كرة ذهبية", "مسلة سوداء", "عمود خشبي", "منارة نيون", "قاعدة طين", "منصة عرض"}
                : new String[]{"Gold Orb", "Obsidian", "Oak Pillar", "Neon Cone", "Clay Bust", "Pedestal"};
    }
}
