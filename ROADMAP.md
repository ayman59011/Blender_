# خارطة طريق Blender Mobile RS (`v0.1.0` → `v2.0`)

خطة تطوير شاملة مبنية على فحص فعلي للشيفرة المصدرية الحالية في `/home/antigravity/blender-mobile-rs` (`6,288` سطر كود عبر `18` ملفاً، بنواة **Rust نقية بدون أي Crates خارجية** وواجهة **Android Java + OpenGL ES 3.0**).

---

## أولاً: تدقيق التطبيق الحالي (`v0.1.0`) — ما تم بناؤه وما ينقصه فعلياً

### 1. ما هو مبني ويعمل اليوم
| المكوّن | الملف | الحجم | الحالة الفعلية |
| :--- | :--- | :---: | :--- |
| الرياضيات | `src/math.rs` | 845 سطر | `Vec2`/`Vec3`/`Vec4`/`Quat`/`Mat4`/`Ray`/`Aabb` مع تقاطع مثلثات `Möller–Trumbore` وحساب `normal_mat3`. |
| الشبكات | `src/mesh.rs` | 512 سطر | `Vertex`/`Mesh`، استخراج حواف `Wireframe`، حساب `Flat/Smooth Normals`، `weld_positions`، و7 أشكال أساسية (`Cube`, `Plane`, `UV Sphere`, `Icosphere`, `Cylinder`, `Cone`, `Torus`). |
| Wavefront OBJ | `src/format_obj.rs` | 225 سطر | استيراد متعدد الكائنات مع الفهارس السالبة وتثليث `n-gons` + تصدير `.obj` بتطبيق التحويلات. |
| glTF / GLB 2.0 | `src/format_gltf.rs` | 655 سطر | محلّل JSON وBase64 مدمج + قراءة `GLB v2` و`POSITION`/`NORMAL`/`TEXCOORD_0`/`indices` وعقد المشهد و`baseColorFactor`. |
| المشهد والتراجع | `src/scene.rs` | 332 سطر | `SceneObject` مسطّح، `Transform` (Euler XYZ)، `Material` (لون/Metallic/Roughness)، `Undo/Redo` حتى 32 خطوة، نسخ/حذف/إضافة. |
| تعديلات الشبكة | `src/edit.rs` | 164 سطر | عمليات على كامل الكائن: `Subdivide`، `Laplacian Smooth`، `Mirror X`، `Flip Normals`، `Twist Y`، `Center Origin`. |
| الكاميرا | `src/camera.rs` | 162 سطر | كاميرا مدارية بنظام `Y-Up`، زوايا جاهزة، تبديل `Persp/Ortho`، `frame_bounds`، وتوليد `screen_ray`. |
| المحرك | `src/engine.rs` | 600 سطر | اختيار الكائنات، سحب Gizmo بمحور/بدون محور، لمس إصبعين (`Pinch`/`Pan`)، أوامر التحرير، ومزامنة حالة JSON. |
| GLES 3.0 | `src/gl.rs` + `src/renderer.rs` | 974 سطر | خلفية متدرجة، شبكة أرضية، 4 أوضاع تظليل (`Wire`, `Solid`, `Material`, `X-Ray`)، تحديد برتقالي، Gizmo، مؤشر محاور زاوية، و3 إعدادات إضاءة. |
| جسر JNI | `src/jni_bridge.rs` | 484 سطر | 26 دالة JNI مطابقة على `arm64-v8a` و`x86_64` مع `catch_unwind` لحماية التطبيق. |
| واجهة Android | `MainActivity.java` + `BlenderGLSurfaceView.java` + `NativeBridge.java` | 1,009 سطر | شريط علوي، شريط أدوات جانبي (`SEL/G/R/S` + قفل `X/Y/Z`)، لوحة `Inspector`/`Outliner`، و`SAF` للاستيراد والتصدير. |
| البناء | `build_apk.sh` | 98 سطر | تجميع Rust release + `LTO` + محاذاة **16KB ELF** + `aapt2`/`d8`/`zipalign`/`apksigner` لإنتاج APK بحجم `593 KB`. |

### 2. الثغرات التقنية الحقيقية المكتشفة في الكود الحالي
1. **استنزاف البطارية والأداء:**
   - `BlenderGLSurfaceView.java:35` يستخدم `RENDERMODE_CONTINUOUSLY` (يرسم 60 FPS حتى عند السكون).
   - `MainActivity.java` يستدعي `getStateJson()` كل `350ms` على خيط الرسم ويعيد بناء جميع عناصر الـ `Outliner` (`removeAllViews()`).
   - `renderer.rs` يعيد رفع بيانات `gizmo_vbo` عبر `glBufferData` في كل إطار حتى دون أي تغيير.
2. **ثغرات الرسوميات:**
   - الـ **Gizmo** واحد فقط (أسهم) لثلاث أدوات (`Move`, `Rotate`, `Scale`)؛ لا توجد حلقات دوران أو مكعبات تحجيم أو مقابض مستوى (`XY/XZ/YZ`).
   - التحديد البرتقالي (Outline) يمدّد الرؤوس على `aNormal` مباشرة، مما يُحدِث فراغات صغيرة عند حواف الأجسام `Flat Shaded` مثل المكعب.
   - لا توجد حروف `X / Y / Z` على مؤشر المحاور أو الـ Gizmo، ولا توجد `MSAA` أو `Textures` أو `Shadow Maps` أو `Frustum Culling`.
3. **ثغرات الذاكرة والاستقرار:**
   - `scene.rs:145` ينسخ المشهد بالكامل في كل خطوة `Undo` (`MAX_UNDO = 32`).
   - `setMaterial()` لا يسجّل خطوة `Undo`.
   - لا يوجد `onTrimMemory()` أو حفظ تلقائي للاستعادة (`Autosave`) عند إغلاق Android للتطبيق في الخلفية.
   - لا يوجد مستودع `git` داخل مجلد `blender-mobile-rs` بعد لتتبع الإصدارات.
4. **ثغرات النمذجة والصيغ:**
   - `edit.rs:8` يقيّد `Subdivide` بحد `25,000` مثلث، و`weld_positions` يستخدم `1e-4` ثابتة.
   - لا يوجد `Edit Mode` حقيقي (تعديل نقاط/حواف/وجوه).
   - الحقل `transform_start` في `engine.rs` يُحفظ عند اللمس لكنه لا يُستخدم في الحساب التراكمي.
   - `format_obj.rs` لا يدعم ملفات `.mtl`؛ و`format_gltf.rs` لا يدعم الصور/الخامات أو التصدير إلى `.glb`.
   - لا يوجد دعم `Z-Up` (المعيار في Blender المكتبي) إلى جانب `Y-Up` الحالي.
5. **ثغرات تجربة Android:**
   - لا يوجد `double-tap` للتركيز، ولا `long-press` (`Pie Menu`)، ولا دعم ضغط القلم (`getPressure()`), ولا لوحة مفاتيح/فأرة للتابلت وSamsung DeX.
   - الواجهة باللغة الإنجليزية فقط دون تعريب/RTL.

---

## ثانياً: الخطوة القادمة المباشرة
ابدأ بـ **المرحلة 0 (`v0.1.5`)** لإصلاح الثغرات الهندسية الحرجة وتهيئة `git` قبل إضافة ميزات ثقيلة، ثم انتقل مباشرة إلى **المرحلة 1 (`v0.2`)** لإضافة ملف المشروع `.brs` وتحسين الـ Gizmo وإدخال الأرقام والواجهة العربية/RTL.

---

## ثالثاً: خطة التطوير الشاملة (17 مرحلة: `v0.1.5` → `v2.0`)

### المرحلة 0 (`v0.1.5`) — الإصلاحات الهندسية وتحصين الأساس ✅ (مكتملة)
*الهدف: تنظيف الكود الحالي ورفع الكفاءة والثبات قبل التوسع.*
- [x] تهيئة مستودع `git` + وسوم إصدارات (`v0.1.0` → `v0.1.5`) + اختبارات تلقائية (`cargo test` 7/7 + فحص `clippy` + تدقيق JNI).
- [x] تحويل `BlenderGLSurfaceView` إلى `RENDERMODE_WHEN_DIRTY` مع طلب الرسم عند التفاعل/التحديث فقط (توفير كبير للبطارية والحرارة).
- [x] إيقاف إعادة رفع `gizmo_vbo` إلا عند تغيّر المحور المظلّل أو الأداة.
- [x] إيقاف إعادة بناء `Outliner` كل `350ms`؛ استخدام **مراقبة اتّساق ذكية (Diff / Signature)** لتحديث الواجهة عند تغيّر المشهد فعلياً فقط.
- [x] إصلاح تشقّق الـ Outline على الأجسام `Flat Shaded` باستخدام **Angle-Weighted Averaged Outline Normals** في قناة `location = 3`.
- [x] تسجيل `Undo` عند تغيير الخامة (`pushMaterialUndo` للألوان وشريطَي Metallic/Roughness) وإضافة `Arc<Mesh>` (`Copy-on-Write`) لمشاركة الذاكرة بين النسخ وخطوات التراجع!
- [x] إزالة تحذير الـ API المهملة في `MainActivity.java` وإضافة `onTrimMemory()` (`trim_undo_keep`) + نافذة `AlertDialog` واضحة للأخطاء.

---

### المرحلة 1 (`v0.2`) — ملف المشروع `.brs` وتجربة اللمس واللغة العربية ✅ (مكتملة ضمن `v0.3.0`)
*الهدف: جعل التطبيق أداة يومية حقيقية لا تفقد عمل المستخدم.*
- [x] **صيغة مشروع أصلية `.brs` (`src/project_brs.rs` — ضغط LZ77 + تحقق FNV-1a + إصدار مدمج + جدول شبكات مشترك):** حفظ واستعادة كامل المشهد، الكاميرا، الإضاءة، الخامات، الأسماء، المجموعات، التسلسل، المؤشر، والإعدادات.
- [x] **الحفظ التلقائي (`Autosave` ذرّي `.tmp` → `rename`) والاستعادة بعد الإغلاق** (`Recovery Prompt` محمي ضد إعادة الفتح عند تبديل اللغة).
- [x] **مقابض `Gizmo` متخصصة لكل أداة:**
  - [x] `Move`: أسهم + مربعات مستوى (`XY`, `XZ`, `YZ`) + مقبض حر مركزي.
  - [x] `Rotate`: حلقات دائرية 3D (`X`, `Y`, `Z`) + حلقة تتبّع خارجية + عرض زاوية الدوران بالدرجات في الـ HUD.
  - [x] `Scale`: خطوط بمكعبات طرفية + تحجيم موحّد مركزي.
- [x] رسم حروف `X / Y / Z` (Vector Stroke Billboards) على مؤشر المحاور والـ Gizmo.
- [x] **لوحة إدخال الأرقام الدقيقة (`Transform Dialog`):** تعديل `Location / Rotation / Scale` بالأرقام + `Apply Transforms` (مع قلب اتجاه المثلثات للمقياس السالب) + `Snap` للتحريك والزاوية والمقياس.
- [x] **دعم اللمس المحسّن:** `Double-tap` للتركيز (`Frame Selected`), ضغط مطوّل لفتح **Pie Menu** دائرية بـ 8 أوامر سريعة.
- [x] **تبديل نظام الإحداثيات (`Y-Up` / `Z-Up`)** ليتطابق مع Blender المكتبي مع شبكة أرضية وكاميرا ديناميكية.
- [x] **التعريب الكامل (العربية / English) ودعم `RTL`** (`Strings.java` مع حفظ الاختيار في `SharedPreferences`).

---

### المرحلة 2 (`v0.3`) — تنظيم المشهد، المجموعات، والتحديد المتعدد ✅ (مكتملة ضمن `v0.3.0`)
*الهدف: إدارة مشاهد كبيرة تحتوي عشرات/مئات الكائنات بسهولة.*
- [x] **علاقات الأب والابن (`Parent / Child`)** مع مصفوفات عالمية ومحلية (`World` / `Local` space)، منع الحلقات المغلقة، وخطوط ربط متقطعة في العرض.
- [x] **المجموعات/المجلدات (`Collections`)** مع إخفاء/إظهار/قفل مجموعة كاملة، نقل العناصر، وألوان تمييز.
- [x] **التحديد المتعدد (`Multi-Selection`)** وإدارة الكائن النشط (`Active Object`) مقابل المحدد (`Selected`) مع حماية `selected_root_ids()` من التحويل المزدوج للأب والابن.
- [x] **إعادة تسمية الكائنات**، **البحث والفلترة (`All/Vis/Sel`)** داخل `Outliner` دون فقدان تركيز لوحة المفاتيح، و**قفل التحويل/الاختيار**.
- [x] **3D Cursor** (وضعه باللمس على سطح مجسم عبر `Ray-Hit` أو الأرضية) + `Origin to Cursor / Geometry / Floor` مع ثبات موقع الهندسة في العالم.
- [x] **إدارة الحافظة (Copy / Paste / Duplicate / Instance Duplicate / Unlink)** — النسخ المرجعية تشارك نفس الـ `Arc<Mesh>` وGPU VBO/VAO!
- [x] **أدوات قياس سريعة (`Measure Tool`):** مسطرة قياس المسافة والفروقات والزاوية بين 2–3 نقاط/كائنات مع قوس زاوية في الـ Viewport.

---

### المرحلة 3 (`v0.4`) — بنية `BMesh` ووضع التحرير (`Edit Mode`) ✅ (مكتملة ضمن `v0.5.0`)
*الهدف: التحول من محرر كائنات إلى محرر هندسة ثلاثية الأبعاد حقيقي.*
- [x] بناء وحدة `src/bmesh.rs` بهيكلة مضلعات قابلة للتحرير تدعم الرباعيات (`Quads`) والمضلعات (`N-gons`) مع إزالة أقطار المثلثات تلقائياً (`quadrangulate(8.0)`) وعرض الحواف الحقيقية في الـ Viewport!
- [x] التبديل النظيف بين **`Object Mode`** و**`Edit Mode`** (`OBJ / EDIT` مع مزامنة `Undo/Redo` وإعادة بناء الـ `BMesh`).
- [x] أنماط اختيار فرعية: **`Vertex`**, **`Edge`**, **`Face`** + `Select Loop`, `Select Ring`, `Select Linked`, `Select All/None/Invert`, `Box Select`, `Lasso Select` مع طبقة رسم شاشة حية (`SelectionOverlayView`).
- [x] **أدوات النمذجة الأساسية:**
  - [x] `Extrude` (وجه/حافة/نقطة + `Extrude Along Normals`).
  - [x] `Inset Faces`.
  - [x] `Bevel` (حواف ونقاط مع تحكم `Segments` و`Width`).
  - [x] `Loop Cut & Slide` (`loop_cut_quad_ring`).
  - [x] `Knife Tool` (قص الوجوه برسم خط باللمس وإسقاط مستوى القص على الشبكة).
  - [x] `Merge / Weld` (`At Center`, `By Distance`).
  - [x] `Dissolve` / `Delete` (Vertex/Edge/Face) / `Fill Face` / `Bridge Edge Loops`.
- [x] **Proportional Editing (التعديل النسبي):** دائرة تأثير مرئية حول محور التحرير وشريط نصف قطر (`Smooth/Sphere/Sharp/Linear`).

---

### المرحلة 4 (`v0.5`) — النمذجة المتقدمة، المنحنيات، والبوليانات ✅ (مكتملة ضمن `v0.5.0`)
*الهدف: بناء أشكال معمارية وصناعية معقّدة بدقة.*
- [x] **العمليات البوليانية (`Boolean`):** `Union`, `Difference`, `Intersect` (بنية `f64` BSP/CSG دقيقة في `src/boolean_csg.rs`).
- [x] **المنحنيات (`Curves`):** `Bézier Curve`, `Path`, `Circle`, تحويل `Curve → Mesh`، و`Parallel-Transport Sweep / Bevel Profile` مع حفظ المنحنيات في `.brs v2` (`src/curves_gen.rs`).
- [x] **النصوص ثلاثية الأبعاد (`3D Text`):** محرّك خطوط شعاعية مجسّمة (`Extrude` + `Bevel`) مدمج بدون مكتبات خارجية للأحرف اللاتينية `A–Z`، `0–9`، `- + . ! _ /` *(دعم ملفات `TTF` الخارجية والتشكيل العربي `HarfBuzz`-style مؤجّل لمرحلة لاحقة)*.
- [x] **الأشكال التوليدية الإضافية:** `Gear`, `Pipe`, `Stairs`, `Arch`, `Grid Terrain`, `Suzanne-lite`.
- [x] `Spin / Lathe` (تدوير مقطع حول محور أو شكل مزهرية افتراضي لصناعة الأواني والأعمدة).
- [x] `Triangulate` و`Quadrangulate` (تحويل مثلثات إلى رباعيات قدر الإمكان) و`Check Manifold / Non-Manifold` مع تقرير الحجم والمساحة السطحية.

---

### المرحلة 5 (`v0.6`) — مكدس المُعدّلات غير المدمر (`Modifier Stack`) ✅ (مكتملة ضمن `v0.7.0`)
*الهدف: تعديلات مرنة قابلة للتعديل والتعطيل والترتيب دون تدمير الشبكة الأصلية.*
- [x] فصل **`Base Mesh`** عن **`Evaluated Mesh`** مع التخزين المؤقت (`base_mesh: Option<Arc<Mesh>>` + حفظ كامل في `.brs v3`).
- [x] المُعدّلات الأساسية (`src/modifiers.rs` — 11 مُعدّلاً نقياً في Rust):
  - [x] `Mirror` (مع `Clipping` و`Merge Threshold` واختيار محاور متعددة).
  - [x] `Subdivision Surface` (`Catmull-Clark` حقيقي + `Simple`).
  - [x] `Solidify` (إعطاء سماكة للأسطح الرقيقة وإغلاق الحواف).
  - [x] `Array` (خطي `Linear` ودائري `Radial`).
  - [x] `Bevel` غير مدمر على الحواف الحادة.
  - [x] `Decimate` (تقليص المثلثات باستخدام `Quadric Error Metrics`).
  - [x] `Displace` (إزاحة بالضوضاء `3D FBM Noise`).
  - [x] `Simple Deform` (`Twist`, `Bend`, `Taper`, `Stretch`).
  - [x] `Remesh` (`Voxel Surface Nets` أو `Smooth`) + `Triangulate` + `Weighted Normal`.
- [x] أزرار إعادة الترتيب (`▲/▼`)، الإخفاء/الإظهار، النسخ (`⧉`)، تعديل القيم، **`Apply`** الفردي، و**`Apply All`**.

---

### المرحلة 6 (`v0.7`) — التسريع المكاني `BVH` ووضع النحت والقلم (`Sculpt Mode`) ✅ (مكتملة ضمن `v0.7.0`)
*الهدف: نحت عضوي سلس يصل إلى عشرات/مئات الآلاف من المثلثات على الهاتف.*
- [x] بناء `src/bvh.rs` (`BVH` قابل للتحديث الجزئي `Refit` بـ O(N)) لتسريع `Ray Picking` والنحت وعزل الأجزاء خارج الكاميرا (`Frustum Culling`).
- [x] **12 فرشاة نحت (`src/sculpt.rs`):** `Draw`, `Clay Strips`, `Grab`, `Snake Hook`, `Smooth`, `Inflate`, `Pinch`, `Flatten`, `Crease`, `Scrape`, `Mask`, `FaceSet`.
- [x] **دعم الأقلام الذكية (`Stylus`):** قراءة `MotionEvent.getPressure()` و`getAxisValue(AXIS_TILT)` وقلب الممحاة (`TOOL_TYPE_ERASER`) ورفض راحة اليد (`Palm Rejection`).
- [x] **التناظر (`Symmetry X/Y/Z` + `Radial`)**.
- [x] **`Delta Undo / Redo` للنحت:** تخزين مواضع/أقنعة النقاط المتغيرة فقط لكل ضربة فرشاة بدل نسخ الشبكة كاملة!
- [x] **تحديد/إخفاء (`Masking` & `Face Sets`)** + **`Dynamic Topology (Dyntopo)`** مبسطة + **`Voxel Remesh`** سريع.
- [x] إظهار **MatCap** مخصّص للنحت (الطين الأحمر **`Clay`** والفضي اللامع **`Chrome`** لفحص الانحناءات مباشرة في الـ Shader دون صور خارجية).

---

### المرحلة 7 (`v0.8`) — فك الإكساء (`UV Unwrap & UV Editor`) ✅ (مكتملة ضمن `v0.9.0`)
*الهدف: تجهيز النماذج للخامات والألعاب والتصدير.*
- [x] طرق `UV Unwrap` (`src/uv.rs`): `Planar`, `Box (Cube)`, `Cylindrical`, `Spherical`, `Smart UV Project` (تقطيع تلقائي حسب الزاوية).
- [x] دعم **`Mark Seam` / `Clear Seam` / `Clear All`** في `Edit Mode` مع عرض الحواف بالأحمر وفك جُزر الـ UV (`SeamUnwrap` عبر تقسيم الجزر + إسقاط مستوٍ متعامد `best-plane conformal basis`، ومخطط لتحسينه مستقبلاً بـ `LSCM`/`ABF` كامل).
- [x] شاشة **UV Editor ثنائية الأبعاد** (`UvEditorView.java` كنافذة عائمة): عرض الـ UV Islands كإطار سلكي فوق `Checker Texture`، تدوير/تحجيم، `Pack Islands` (`Shelf Packing`)، و`Checker Texture` لاختبار التمدد.
- [x] دعم عدة قنوات UV (`UVMap`, `UVMap.001`) مع الحفظ/الاسترجاع ضمن صيغة `.brs` v4.

---

### المرحلة 8 (`v0.9`) — التلوين ثلاثي الأبعاد (`Vertex Paint & Texture Paint`) ✅ (مكتملة ضمن `v0.9.0`)
*الهدف: الرسم مباشرةً على سطح المجسم باللمس أو القلم.*
- [x] **Vertex Paint (`src/paint.rs`):** تلوين النقاط مباشرةً مع VBO ديناميكي منفصل (`layout(location=4)`) و`Blend Modes` (`Mix`, `Add`, `Multiply`, `Erase`) ودعم الضغط والأقنعة.
- [x] **Texture Paint:** الرسم على خامة `RGBA8` (`256×256` افتراضياً) مرتبطة بالـ UV مباشرةً في الـ 3D Viewport (مبني على `BVH` + `Barycentric Lookup`!).
- [x] فرش رسم بأشكال `Alpha` (`Soft`, `Hard`, `Square`, `Noise`)، منتقي ألوان (`Eyedropper`)، و**لوحة ألوان مفضلة (`Color Palettes` بـ 10 ألوان)**.
- [x] **`Flood Fill`، `Blur`، `Smear`، و`Symmetry Paint (X/Y/Z)`**.
- [x] **خبز تلقائي بسيط (`Bake`):** `Ambient Occlusion` و`Normal` (يدعم الخبز من High-Poly إلى Low-Poly عبر `BVH`) و`Cavity Mask`.

---

### المرحلة 9 (`v1.0`) — الخامات `PBR` والصور ومحرّر العقد (`Shader Nodes`) ✅ (مكتملة ضمن `v1.1.0`)
*الهدف: خامات واقعية ومتوافقة مع معيار glTF 2.0.*
- [x] فك تشفير وتخزين الصور (`PNG`, `JPEG`, `WebP` عبر `BitmapFactory` الأصلي + **`HDR` بـ Rust نقي**) مع تقليص ذكي للأبعاد (`≤1024px`) وتوليد **Mipmaps** (`glGenerateMipmap` + هرم CPU).
- [x] دعم كامل لقنوات `PBR Metallic-Roughness` (`Cook-Torrance GGX`): `Base Color`, `Metallic`, `Roughness`, `Normal Map` (عبر مشتقات `dFdx/dFdy`), `Emission`, `Ambient Occlusion`, `Alpha Clip/Blend`.
- [x] خامات إجرائية (`Procedural`) مدمجة في الـ Shader: `Noise`, `Voronoi`, `Checker`, `Gradient`, `Brick`, `Wave` مع `Bump` إجرائي.
- [x] **محرّر عقد مبسّط للمس (`ShaderGraphView.java` + `src/pbr.rs`):** عرض العقد والروابط، قوالب عقد (`PBR`, `Gold`, `Lava`, `Marble`, `Neon`, `Rust`) مع توليد GLSL ديناميكي و**`Shader Cache`** بمفتاح `FNV-1a`.
- [x] مكتبة خامات جاهزة (`Material Library`: 8 خامات — معدن، خشب، زجاج، بلاستيك، خرسانة، طين، رخام، قماش).
- [x] دعم **تعدد الخامات لكل كائن** (`Material Slots` + إسناد الوجوه + الحفظ ضمن `.brs` v5).

---

### المرحلة 10 (`v1.1`) — الإضاءة، الظلال، والبيئات (`Lights & IBL`) ✅ (مكتملة ضمن `v1.1.0`)
*الهدف: إخراج بصري قريب من Eevee داخل الهاتف.*
- [x] كائنات إضاءة حقيقية داخل الـ `Outliner` (`src/lights_env.rs`): **`Directional (Sun)`**, **`Point`**, **`Spot`**, و**`Area (Lite)`** حتى 8 إضاءات متزامنة مع `Gizmo` سلكي ومخروط توجيه.
- [x] **خرائط ظلال (`Shadow Maps`):** `PCF 3×3 Soft Shadows` للشمس مع اختيار الدقة (`512` / `1024` / `2048`).
- [x] **الإضاءة البيئية (`IBL / HDRI`):** مفكك ملفات `.hdr` نقي (`Radiance RGBE + RLE`)، حساب `Hemisphere Irradiance` وخريطة البيئة متساوية المستطيلات، وخلفية **`Procedural Sky`** (شمس/غروب).
- [x] **مؤثرات ما بعد المعالجة (`Post-Processing`):** `FXAA-lite`, `Bloom`, `SSAO-lite` (عمق الحواف), `Tone Mapping (ACES / AgX-lite)`, `Vignette`, و`Color Balance`.
- [x] **Shadow Catcher** وعرض الأصول على خلفية شفافة (`Alpha`) أو استوديو.

---

### المرحلة 11 (`v1.2`) — منظومة الاستيراد والتصدير الشاملة (`Asset I/O`) ✅ (مكتملة ضمن `v1.2.0`)
*الهدف: تكامل سلس مع Blender المكتبي ومحركات الألعاب والطباعة ثلاثية الأبعاد.*
- [x] **تصدير `.glb` / `.gltf 2.0` كامل** (`src/asset_io.rs`): العقد، التسلسل الهرمي (`children`)، التحويلات (`matrix`)، `UVs`، خامات `PBR`، وتضمين صور **PNG** نقية (`CRC32` + `Adler32` بدون مكتبات خارجية).
- [x] **استيراد `.gltf` كامل** مع `.bin` والصور الخارجية (عبر اختيار مجلد SAF `ACTION_OPEN_DOCUMENT_TREE` أو أرشيف `.zip` باستخراج `ZipInputStream`).
- [x] **دعم صيغ الطباعة ثلاثية الأبعاد والـ CAD الخفيف:** **`STL` (ثنائي ونصي)**، **`PLY` (نصي)**، **`3MF` (مضغوط بـ ZIP على Android + XML نقي)**، و**`Wavefront .mtl`** (استيراد وتصدير).
- [x] **أدوات فحص الطباعة ثلاثية الأبعاد:** حساب الحجم (`cm³`), المساحة السطحية (`cm²`), الأبعاد (`cm`), كشف الفجوات (`Holes`) والحواف غير المتجانسة (`Non-Manifold`), وفحص السماكة الدنيا (`mm` عبر `BVH`).
- [x] خيارات تصدير متقدمة (`Selected Only`, `Apply Modifiers`, `Scale Unit: m/cm/mm/in`, `Up Axis: Y/Z-Up`).
- [x] **مشاركة مباشرة عبر Android Share Sheet** (`ShareProvider` نقي بدون AndroidX) + استيراد النماذج مباشرة من `Downloads` وتطبيقات الملفات.

---

### المرحلة 12 (`v1.3`) — العظام والربط والتحريك الهيكلي (`Rigging & Skinning`) ✅ (الأساس مكتمل ضمن `v1.4.0`)
*الهدف: تحريك الشخصيات والآليات داخل الهاتف.*
- [x] كائن **`Armature`** وهيكلة العظام (`Bone Head/Tail/Roll/Parent`) مع **X-Ray Bone Display** (مجسمات عظام ثمانية الأوجه `Octahedral`).
- [x] `Automatic Weights` (وزن تلقائي بالمسافة/`Heat`-lite، أعلى 4 أوزان لكل رأس) + **`Weight Paint`** باللمس والألوان الحرارية (`Blue→Cyan→Green→Yellow→Red`) مع الطرح والتطبيع.
- [x] ربط `Skinning` داخل الـ Vertex Shader (`GPU LBS` — Linear Blend Skinning، حتى 48 عظمة على GPU!).
- [x] **`Inverse Kinematics (IK)`** خفيف (`FABRIK` بسلسلة حتى 4 عظام نحو `3D Cursor`).
- [ ] استيراد وتصدير **`glTF Skins`** لعرض وتحريك شخصيات مصدّرة من Blender (مخطط لتحديث لاحق).
- [x] مكتبة وضعيات (`Pose Library`) لحفظ واسترجاع أوضاع الشخصية (`Rest Pose` / `Pose Rotation` / حذف وتطبيق).

---

### المرحلة 13 (`v1.4`) — الخط الزمني والرسوم المتحركة والكاميرات (`Animation`) ✅ (الأساس مكتمل ضمن `v1.4.0`)
*الهدف: إنتاج مشاهد متحركة ومقاطع فيديو قصيرة.*
- [x] **كائن كاميرا فعلي (`Camera Object`)** مع `Focal Length`, إعدادات `DOF` محفوظة في `.brs` v6، معاينة `Cam View`، مجسم إحباط الكاميرا (`Frustum Gizmo`)، وتبديل متعدد الكاميرات.
- [x] **Timeline تفاعلي** في أسفل الشاشة: `Play/Pause`, `Loop`, `FPS` (`24/30/60`), `Frame Scrubbing`, و`Auto-Key`.
- [x] **`Keyframes`** للموقع/الدوران/الحجم/لون الخامة/شدة الإضاءة/العظام/البعد البؤري للكاميرا.
- [x] **محرّر منحنيات (`Graph Editor`)** تفاعلي مع أنواع استيفاء (`Constant`, `Linear`, `Bezier`, `Ease`).
- [ ] **تصدير الحركة:** **تسجيل فيديو `MP4`** (`MediaCodec`) أو **تسلسل صور `PNG`** أو **`.glb` متحرك** (مخطط لتحديث لاحق).

---

### المرحلة 14 (`v1.5`) — المحاكاة الخفيفة والتوليد الإجرائي ✅ (مكتملة ضمن `v1.6.0`)
*الهدف: إضافات ديناميكية ذكية بدون إرهاق معالج الهاتف.*
- [x] **توزيع العناصر (`Scatter / Instancing`):** نشر عناصر على السطح/التضاريس ودمجها في دفعة رسم واحدة (`bake_instances_mesh`) لتقليل الـ Draw Calls واستهلاك الذاكرة.
- [x] **فيزياء الأجسام الصلبة الخفيفة (`Rigid Body Lite`):** جاذبية، أرضية، اصطدام كرات/أجسام مع `Bake to Keyframes` مرتبط بالخط الزمني (`v1.4`).
- [x] **محاكاة قماش مبسّطة (`Cloth / Soft Body Lite`):** تكامل `Verlet` بقيود مسافات متعددة التكرارات مع رياح وأرضية.
- [x] **تضاريس إجرائية (`Terrain Generator`):** ضوضاء `FBM` متعددة الطبقات + أدوات رفع وخفض التضاريس عند `3D Cursor`.
- [x] **Geometry Nodes-lite:** سلسلة عقد إجرائية مبسطة (`Grid` → `Noise` → `Scatter` → `Instance`).

---

### المرحلة 15 (`v1.6`) — التصيير المتقدّم وربط Blender Desktop (`Render & Bridge`) ✅ (مكتملة ضمن `v1.6.0`)
*الهدف: الجمع بين خفة الهاتف وقوة الحاسوب عند الحاجة.*
- [x] **تصيير `PNG` مع خيار الخلفية الشفافة** ومشاركة مباشرة عبر `ShareProvider` (معاينة داخل التطبيق).
- [x] **Path Tracer مصغّر على CPU بـ Rust (تجريبي):** تصيير متعدد الخيوط (`std::thread` + `BVH`) مع إضاءة غير مباشرة وانعكاسات معدنية وظلال شمسية.
- [x] **مؤثرات `Compositor`:** تعديل التعرض (`Exposure`) والتباين (`Contrast`) والتشبع (`Saturation`) والتوهّج (`Bloom`) وإزالة الضوضاء (`Denoise`) محفوظة في `.brs` v7.
- [x] **جسر `Blender Desktop Bridge` (اختياري):** أداة مرافقة `tools/blender_desktop_bridge.py` + عميل شبكي نقي بـ `std::net` لإرسال `.glb`/`.brs` عبر `Wi-Fi`.

---

### المرحلة 16 (`v2.0`) — البرمجة الإجرائية، الأجهزة اللوحية، ومكتبة الأصول ✅ (الأساس مكتمل ضمن `v2.0.0`)
*الهدف: وصول التطبيق لمستوى منتج متكامل مع نواة Rust نقية بدون مكتبات خارجية.*
- [x] **مُصيّر `Vulkan` اختياري (`v3.0.0`):** محمّل `libvulkan.so` ديناميكي نقي بـ Rust (`src/vulkan_backend.rs`) يكتشف الـ GPU وإصدار Vulkan وطابور الحوسبة `VK_QUEUE_COMPUTE_BIT`، مع إبقاء التصيير على `OpenGL ES 3.0` لأقصى استقرار.
- [x] **نوى الحوسبة المتوازية (`Compute Kernels` — `v3.0.0`):** في `src/compute_kernels.rs` لنحت التنعيم المتوازي (`SculptSmooth`) والفيزياء (`PhysicsBurst`) وإضاءة الانسداد المحيطي (`RenderVertexAO`).
- [x] **محرك سكربتات خفيف وآمن (Pure-Rust Procedural DSL):** أوامر `add/move/rot/scale/color/mat/scatter/repeat` مع أمثلة جاهزة.
- [x] **دعم الأجهزة اللوحية و`Samsung DeX`:** اختصارات لوحة المفاتيح (`G/R/S/X/Y/Z/Tab/Space/Ctrl+Z/Ctrl+Shift+Z/Delete/H`).
- [x] **مكتبة الأصول المحلية (`Asset Browser`):** 6 أصول جاهزة (`Gold Orb`, `Obsidian`, `Oak Pillar`, `Neon Cone`, `Clay Bust`, `Pedestal`) للإدراج بنقرة واحدة.
- [x] **لوحة تشخيص الأداء (`Profiler HUD`):** عرض `Backend`, `Objects`, `Bones`, `Tracks`, `Verts`, `Tris`, الذاكرة المقدرة (`KB`), و`Undo` مع تحذيرات ذكية.
- [x] **توقيع APK مستمر** بنفس المفتاح الدائم (`com.blenderrs.app` — `versionCode = 11`).

---

## رابعاً: القواعد الهندسية الحاكمة طوال كل المراحل (حدود Android)
1. **عدم حشر Python أو Cycles داخل التطبيق:** نحافظ على نواة Rust صغيرة وسريعة (~`0.6–6 MB` حسب المراحل) ونتكامل مع Blender Desktop عبر `.glb` والجسر الشبكي.
2. **ميزانية الذاكرة والحرارة:** كل ميزة ثقيلة (`Sculpt`, `Undo`, `Textures`, `Shadows`) يجب أن تحمل سقوفاً ديناميكية تتكيّف مع ذاكرة الجهاز الفعلية.
3. **كل مرحلة = APK قابل للاستخدام:** لا تُفتح مرحلة جديدة قبل أن تنجح اختبارات `cargo test`، ومطابقة رموز `JNI`، ومحاذاة `16KB ELF`، وتوقيع `APK`.
4. **معمارية نظيفة دون تضخّم:** إبقاء الواجهة رفيعة (Java/Kotlin) وكل المنطق والحسابات والرسوميات داخل Rust.
