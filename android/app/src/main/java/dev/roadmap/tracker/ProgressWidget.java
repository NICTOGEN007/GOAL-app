package dev.roadmap.tracker;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.widget.RemoteViews;

import org.json.JSONObject;

/** Home-screen widget: current week, today's block and progress. */
public class ProgressWidget extends AppWidgetProvider {

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        RemoteViews views = build(context);
        for (int id : ids) {
            manager.updateAppWidget(id, views);
        }
    }

    static void updateAll(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) {
            return;
        }
        int[] ids = manager.getAppWidgetIds(new ComponentName(context, ProgressWidget.class));
        if (ids != null && ids.length > 0) {
            RemoteViews views = build(context);
            for (int id : ids) {
                manager.updateAppWidget(id, views);
            }
        }
    }

    private static RemoteViews build(Context context) {
        RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget_progress);
        JSONObject schedule = Schedule.load(context);
        JSONObject today = Schedule.today(schedule);

        String line1 = context.getString(R.string.app_name).toUpperCase();
        String line2 = context.getString(R.string.widget_open);
        String line3 = "";
        int percent = -1;
        if (today != null) {
            line1 = today.optString("line1", line1);
            line2 = today.optString("line2", line2);
            line3 = today.optString("line3", "");
            percent = today.optInt("pct", -1);
        }
        views.setTextViewText(R.id.line1, line1);
        views.setTextViewText(R.id.line2, line2);
        views.setTextViewText(R.id.line3, line3);
        views.setViewVisibility(R.id.line3, line3.isEmpty() ? View.GONE : View.VISIBLE);

        if (percent >= 0) {
            views.setViewVisibility(R.id.bar, View.VISIBLE);
            views.setProgressBar(R.id.bar, 100, percent, false);
        } else {
            views.setViewVisibility(R.id.bar, View.GONE);
        }

        String footer = "";
        if (schedule != null) {
            int overall = schedule.optInt("overall", 0);
            int streak = schedule.optInt("streak", 0);
            footer = context.getString(R.string.widget_overall, overall);
            if (percent >= 0) {
                footer = context.getString(R.string.widget_week, percent) + "  ·  " + footer;
            }
            if (streak > 0) {
                footer += "  ·  " + context.getResources().getQuantityString(R.plurals.widget_streak, streak, streak);
            }
        }
        views.setTextViewText(R.id.footer, footer);

        PendingIntent open = PendingIntent.getActivity(
                context, 0, new Intent(context, MainActivity.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        views.setOnClickPendingIntent(R.id.widget_root, open);
        return views;
    }
}
