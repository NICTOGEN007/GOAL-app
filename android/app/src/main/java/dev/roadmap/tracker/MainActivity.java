package dev.roadmap.tracker;

import android.Manifest;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.webkit.CookieManager;
import android.webkit.WebStorage;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.TimeZone;

/**
 * Hosts the Rust UI (libroadmap.so). The public methods below are called from
 * Rust over JNI, on the Rust thread, so anything touching views or starting
 * activities hops to the UI thread first.
 */
public class MainActivity extends NativeActivity {
    private static final int REQ_EXPORT = 41;
    private static final int REQ_IMPORT = 42;
    private static final int REQ_NOTIFICATIONS = 43;
    private static final long MAX_IMPORT_BYTES = 4L * 1024 * 1024;

    private volatile String pendingExportPath;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // The Rust UI draws behind the system bars and pads itself.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().setDecorFitsSystemWindows(false);
        }
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            getWindow().setNavigationBarContrastEnforced(false);
        }
        Schedule.apply(getApplicationContext());
    }

    // ---- called from Rust ----

    public int utcOffsetSeconds() {
        return TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000;
    }

    public void openUrl(final String url) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
            } catch (Exception e) {
                Toast.makeText(this, R.string.no_browser, Toast.LENGTH_SHORT).show();
            }
        });
    }

    /** schedule.json changed: move the reminder alarm and redraw the widget. */
    public void syncSchedule() {
        final android.content.Context context = getApplicationContext();
        runOnUiThread(() -> Schedule.apply(context));
    }

    public void requestNotificationPermission() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return;
        }
        runOnUiThread(() -> {
            if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFICATIONS);
            }
        });
    }

    /** Opens the LeetCode sign-in screen. It leaves the login in files/leetcode_login_pending.txt for Rust. */
    public void openLeetCodeLogin() {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(this, LeetCodeLoginActivity.class));
            } catch (Exception e) {
                Toast.makeText(this, R.string.login_failed, Toast.LENGTH_SHORT).show();
            }
        });
    }

    /** Forgets everything the sign-in screen's web view kept, and any login file not yet picked up. */
    public void clearLeetCodeCookies() {
        new File(getFilesDir(), "leetcode_login_pending.txt").delete();
        runOnUiThread(() -> {
            CookieManager cookies = CookieManager.getInstance();
            cookies.removeAllCookies(null);
            cookies.flush();
            WebStorage.getInstance().deleteAllData();
        });
    }

    /** Lets the user choose where to save the backup file Rust already wrote at {@code path}. */
    public void exportBackup(final String path, final String suggestedName) {
        pendingExportPath = path;
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("application/json");
            intent.putExtra(Intent.EXTRA_TITLE, suggestedName);
            try {
                startActivityForResult(intent, REQ_EXPORT);
            } catch (Exception e) {
                Toast.makeText(this, R.string.no_file_picker, Toast.LENGTH_SHORT).show();
            }
        });
    }

    /** Opens the file picker. The chosen file is copied to files/import_pending.json for Rust to read. */
    public void pickImport() {
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            try {
                startActivityForResult(intent, REQ_IMPORT);
            } catch (Exception e) {
                Toast.makeText(this, R.string.no_file_picker, Toast.LENGTH_SHORT).show();
            }
        });
    }

    // ---- results ----

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        if (requestCode == REQ_EXPORT) {
            String path = pendingExportPath;
            pendingExportPath = null;
            if (path == null) {
                return;
            }
            try (InputStream in = new FileInputStream(path);
                    OutputStream out = getContentResolver().openOutputStream(uri)) {
                copy(in, out, Long.MAX_VALUE);
                Toast.makeText(this, R.string.backup_saved, Toast.LENGTH_SHORT).show();
            } catch (Exception e) {
                Toast.makeText(this, R.string.backup_failed, Toast.LENGTH_LONG).show();
            }
        } else if (requestCode == REQ_IMPORT) {
            File target = new File(getFilesDir(), "import_pending.json");
            File partial = new File(getFilesDir(), "import_pending.part");
            try (InputStream in = getContentResolver().openInputStream(uri);
                    OutputStream out = new FileOutputStream(partial)) {
                copy(in, out, MAX_IMPORT_BYTES);
            } catch (Exception e) {
                partial.delete();
                writeText(new File(getFilesDir(), "import_error.txt"), getString(R.string.import_failed));
                return;
            }
            if (!partial.renameTo(target)) {
                partial.delete();
            }
        }
    }

    private static void copy(InputStream in, OutputStream out, long limit) throws Exception {
        if (in == null || out == null) {
            throw new IllegalStateException("stream unavailable");
        }
        byte[] buffer = new byte[16 * 1024];
        long total = 0;
        int read;
        while ((read = in.read(buffer)) > 0) {
            total += read;
            if (total > limit) {
                throw new IllegalStateException("file too large");
            }
            out.write(buffer, 0, read);
        }
        out.flush();
    }

    private static void writeText(File file, String text) {
        try (OutputStream out = new FileOutputStream(file)) {
            out.write(text.getBytes("UTF-8"));
        } catch (Exception ignored) {
        }
    }
}
