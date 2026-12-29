# Release & Signing Guide — `blender-mobile-rs`

## Persistent Signing Keystore
- Path (git-ignored): `keystore/blenderrs.keystore`
- Package ID: `com.blenderrs.app`
- Certificate SHA-256: `33c3f696e0657370a0489ba32ce123e59cc35cdec36430fd9537637cebb35638`
- **IMPORTANT:** Always keep an encrypted offline backup of `keystore/blenderrs.keystore`. Never commit the keystore to Git. Keeping the same key allows seamless in-place updates on Android phones without uninstalling previous versions.

## Release Checklist
1. Bump `version` in `Cargo.toml`.
2. Bump `android:versionCode` (+1) and `android:versionName` in `android/AndroidManifest.xml`.
3. Update the renderer init log string in `src/jni_bridge.rs`.
4. Run `cargo test` and verify 0 failures / 0 warnings.
5. Run `./build_apk.sh`.
6. Verify APK with:
   - `aapt2 dump badging blender-mobile-rs.apk`
   - `apksigner verify --print-certs blender-mobile-rs.apk`
   - `llvm-readelf -l` (`LOAD` alignment `0x4000` on `arm64-v8a` & `x86_64`)
   - `llvm-nm -D --defined-only` (100% JNI parity with `NativeBridge.java`)
7. Commit, tag `vX.Y.Z`, and push to `origin main:refs/heads/blender-mobile-rs --tags`.
8. Optionally publish the signed APK on **GitHub Releases** via `gh release create vX.Y.Z blender-mobile-rs.apk`.
