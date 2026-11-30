package dev.roadmap.tracker;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;

/**
 * Shows LeetCode's own sign-in page. When the login cookie appears, it is
 * written to files/leetcode_login_pending.txt for the Rust side to pick up
 * (and move to its private file), and this screen closes.
 *
 * The cookie only ever lives in the web view's store and in that one file.
 * It is never logged, shown or sent anywhere by this class.
 */
public class LeetCodeLoginActivity extends Activity {
    private static final String LOGIN_URL = "https://leetcode.com/accounts/login/";
    private static final String SITE = "https://leetcode.com";
    private static final String PENDING = "leetcode_login_pending.txt";
    private static final long POLL_MS = 1000;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private WebView web;
    private boolean finished;

    private final Runnable poll = new Runnable() {
        @Override
        public void run() {
            if (!finished) {
                checkLogin();
                handler.postDelayed(this, POLL_MS);
            }
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        web = new WebView(this);
        root.addView(web, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(root);
        // Keep the page clear of the status and navigation bars.
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });

        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setSupportMultipleWindows(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setSaveFormData(false);

        CookieManager cookies = CookieManager.getInstance();
        cookies.setAcceptCookie(true);
        cookies.setAcceptThirdPartyCookies(web, true);

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                // Stay on web pages (GitHub sign-in needs github.com); never hand off to other apps.
                String scheme = request.getUrl().getScheme();
                return !"https".equals(scheme) && !"http".equals(scheme);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                checkLogin();
            }
        });
        web.loadUrl(LOGIN_URL);
    }

    @Override
    protected void onResume() {
        super.onResume();
        handler.postDelayed(poll, POLL_MS);
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(poll);
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacks(poll);
        if (web != null) {
            ((ViewGroup) web.getParent()).removeView(web);
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        if (web != null && web.canGoBack()) {
            web.goBack();
        } else {
            super.onBackPressed();
        }
    }

    /** Looks for the session cookie and, once it is there, hands it over and closes. */
    private void checkLogin() {
        if (finished) {
            return;
        }
        String header = CookieManager.getInstance().getCookie(SITE);
        if (header == null) {
            return;
        }
        String session = null;
        String csrf = "";
        for (String part : header.split(";")) {
            String p = part.trim();
            if (p.startsWith("LEETCODE_SESSION=")) {
                session = p.substring("LEETCODE_SESSION=".length());
            } else if (p.startsWith("csrftoken=")) {
                csrf = p.substring("csrftoken=".length());
            }
        }
        if (session == null || session.isEmpty() || hasLineBreak(session) || hasLineBreak(csrf)) {
            return;
        }
        File dir = getFilesDir();
        File partial = new File(dir, PENDING + ".part");
        File target = new File(dir, PENDING);
        try (OutputStream out = new FileOutputStream(partial)) {
            partial.setReadable(false, false);
            partial.setReadable(true, true);
            out.write(("LEETCODE_SESSION=" + session + "\ncsrftoken=" + csrf + "\n").getBytes("UTF-8"));
            out.flush();
        } catch (Exception e) {
            partial.delete();
            return;
        }
        if (!partial.renameTo(target)) {
            partial.delete();
            return;
        }
        finished = true;
        finish();
    }

    private static boolean hasLineBreak(String s) {
        return s.indexOf('\n') >= 0 || s.indexOf('\r') >= 0;
    }
}
