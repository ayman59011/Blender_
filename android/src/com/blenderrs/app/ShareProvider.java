package com.blenderrs.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * Minimal zero-dependency ContentProvider serving exported files from getCacheDir()/shared/
 * for Android Share Sheet (Intent.ACTION_SEND) without AndroidX FileProvider.
 */
public class ShareProvider extends ContentProvider {
    public static final String AUTHORITY = "com.blenderrs.app.share";

    @Override
    public boolean onCreate() {
        return true;
    }

    private File resolveFile(Uri uri) throws FileNotFoundException {
        if (getContext() == null) throw new FileNotFoundException("No context");
        String name = uri.getLastPathSegment();
        if (name == null || name.contains("..") || name.contains("/")) {
            throw new FileNotFoundException("Invalid path");
        }
        File dir = new File(getContext().getCacheDir(), "shared");
        File f = new File(dir, name);
        if (!f.exists()) throw new FileNotFoundException("Missing shared file: " + name);
        return f;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File f = resolveFile(uri);
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        String s = uri.toString().toLowerCase();
        if (s.endsWith(".glb")) return "model/gltf-binary";
        if (s.endsWith(".gltf")) return "model/gltf+json";
        if (s.endsWith(".stl")) return "model/stl";
        if (s.endsWith(".3mf")) return "model/3mf";
        if (s.endsWith(".obj") || s.endsWith(".mtl") || s.endsWith(".ply")) return "text/plain";
        if (s.endsWith(".brs")) return "application/octet-stream";
        return "application/octet-stream";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String sel, String[] selArgs, String sort) {
        try {
            File f = resolveFile(uri);
            String[] cols = new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
            MatrixCursor mc = new MatrixCursor(cols);
            mc.addRow(new Object[]{f.getName(), f.length()});
            return mc;
        } catch (FileNotFoundException e) {
            return null;
        }
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) { return null; }

    @Override
    public int delete(Uri uri, String sel, String[] selArgs) { return 0; }

    @Override
    public int update(Uri uri, ContentValues values, String sel, String[] selArgs) { return 0; }
}
