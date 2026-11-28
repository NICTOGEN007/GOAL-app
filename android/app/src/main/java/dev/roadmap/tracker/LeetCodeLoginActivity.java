package dev.roadmap.tracker;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;

/**
 * The LeetCode sign-in screen, inside the app: a title bar in the app's colours
 * over LeetCode's own sign-in page (its robot check only works on that page).
 *
 * It starts from an empty cookie store, and it closes only once LeetCode itself
 * says the user is signed in. A LEETCODE_SESSION cookie alone is not proof:
 * LeetCode can set one before sign-in. The login cookie is then written to
 * files/leetcode_login_pending.txt for the Rust side to pick up.
 *
 * The cookie only ever lives in the web view's store and in that one file.
 * It is never logged, shown or sent anywhere by this class.
 */
public class LeetCodeLoginActivity extends Activity {
    private static final String LOGIN_URL = "https://leetcode.com/accounts/login/";
    private static final String SITE = "https://leetcode.com";
    private static final String PENDING = "leetcode_login_pending.txt";
    private static final long POLL_MS = 1500;

    private static final int BG = Color.rgb(0x0e, 0x0f, 0x12);
    private static final int TEXT = Color.rgb(0xf5, 0xf6, 0xf8);
    private static final int TEXT_2 = Color.rgb(0x7d, 0x82, 0x8e);
    private static final int SURFACE = Color.rgb(0x21, 0x23, 0x29);

    /**
     * Asks LeetCode, from inside its own page, whether this session is signed in.
     * The answer is left in window.__lcSigned for the next poll to read.
     */
    private static String askJs(String csrf) {
        // The token comes from the cookie store (the page may not be able to read it)
        // and is only inserted when it is plain letters and digits.
        String token = csrf.matches("[A-Za-z0-9]{1,128}") ? csrf : "";
        return "(function(){if(window.__lcBusy)return;window.__lcBusy=true;"
            + "fetch('/graphql/',{method:'POST',credentials:'include',"
            + "headers:{'content-type':'application/json','x-csrftoken':'" + token + "'},"
            + "body:JSON.stringify({query:'query{userStatus{isSignedIn}}'})})"
            + ".then(function(r){return r.json()})"
            + ".then(function(j){window.__lcSigned=(j&&j.data&&j.data.userStatus&&j.data.userStatus.isSignedIn)?'yes':'no'})"
            + ".catch(function(){window.__lcSigned='err'})"
            + ".then(function(){window.__lcBusy=false})})()";
    }
    private static final String READ_JS =
            "(function(){var s=window.__lcSigned||'';window.__lcSigned='';return s})()";

    private final Handler handler = new Handler(Looper.getMainLooper());
    private WebView web;
    private boolean finished;
    private boolean loaded;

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
        getWindow().setStatusBarColor(BG);
        getWindow().setNavigationBarColor(BG);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BG);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });

        root.addView(titleBar(), new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        web = new WebView(this);
        web.setBackgroundColor(BG);
        root.addView(web, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        setContentView(root);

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
                // Stay inside this screen for web pages (GitHub sign-in needs github.com);
                // never hand off to a browser or another app.
                String scheme = request.getUrl().getScheme();
                return !"https".equals(scheme) && !"http".equals(scheme);
            }
        });

        // Start from nothing, and load the page only once the old cookies are really gone,
        // so a stale or anonymous cookie can never pass for a login.
        new File(getFilesDir(), PENDING).delete();
        WebStorage.getInstance().deleteAllData();
        cookies.removeAllCookies(done -> {
            cookies.flush();
            if (web != null && !finished) {
                loaded = true;
                web.loadUrl(LOGIN_URL);
            }
        });
    }

    private LinearLayout titleBar() {
        int pad = dp(20);
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(pad, dp(14), dp(12), dp(14));
        bar.setBackgroundColor(BG);

        LinearLayout texts = new LinearLayout(this);
        texts.setOrientation(LinearLayout.VERTICAL);
        TextView title = new TextView(this);
        title.setText("Log in to LeetCode");
        title.setTextColor(TEXT);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 20);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        TextView hint = new TextView(this);
        hint.setText("Email or GitHub. Google sign-in doesn't work inside apps.");
        hint.setTextColor(TEXT_2);
        hint.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        texts.addView(title);
        texts.addView(hint);
        bar.addView(texts, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView close = new TextView(this);
        close.setText("✕");
        close.setTextColor(TEXT);
        close.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        close.setGravity(Gravity.CENTER);
        android.graphics.drawable.GradientDrawable round = new android.graphics.drawable.GradientDrawable();
        round.setColor(SURFACE);
        round.setCornerRadius(dp(22));
        close.setBackground(round);
        close.setContentDescription("Close");
        close.setOnClickListener(v -> finish());
        bar.addView(close, new LinearLayout.LayoutParams(dp(44), dp(44)));
        return bar;
    }

    private int dp(float v) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()));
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

    /**
     * Once a session cookie exists and the page is on leetcode.com, reads LeetCode's
     * last answer to "am I signed in?" and asks again. Hands over only on a yes.
     */
    private void checkLogin() {
        if (finished || web == null || !loaded) {
            return;
        }
        String url = web.getUrl();
        Uri page = url == null ? null : Uri.parse(url);
        if (page == null || !"leetcode.com".equals(page.getHost())) {
            return;
        }
        String[] found = sessionCookies();
        if (found == null) {
            return;
        }
        web.evaluateJavascript(READ_JS, value -> {
            if ("\"yes\"".equals(value)) {
                handOver();
            } else if (web != null && !finished) {
                web.evaluateJavascript(askJs(found[1]), null);
            }
        });
    }

    /** The LEETCODE_SESSION and csrftoken values, or null while there is no session cookie. */
    private String[] sessionCookies() {
        String header = CookieManager.getInstance().getCookie(SITE);
        if (header == null) {
            return null;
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
            return null;
        }
        return new String[] {session, csrf};
    }

    /** Writes the confirmed login for the Rust side and closes. */
    private void handOver() {
        if (finished) {
            return;
        }
        String[] found = sessionCookies();
        if (found == null) {
            return;
        }
        File dir = getFilesDir();
        File partial = new File(dir, PENDING + ".part");
        File target = new File(dir, PENDING);
        try (OutputStream out = new FileOutputStream(partial)) {
            partial.setReadable(false, false);
            partial.setReadable(true, true);
            out.write(("LEETCODE_SESSION=" + found[0] + "\ncsrftoken=" + found[1] + "\n").getBytes("UTF-8"));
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
