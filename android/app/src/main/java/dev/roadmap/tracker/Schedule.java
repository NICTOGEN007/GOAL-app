package dev.roadmap.tracker;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.text.SimpleDateFormat;
import java.util.Calendar;
import java.util.Date;
import java.util.Locale;

/**
 * Reads files/schedule.json, which the Rust side rewrites whenever progress
 * changes. It holds one entry per day for the next four weeks, so nothing
 * about the roadmap has to be worked out here.
 */
final class Schedule {
    private Schedule() {}

    static JSONObject load(Context context) {
        File file = new File(context.getFilesDir(), "schedule.json");
        if (!file.exists()) {
            return null;
        }
        try (InputStream in = new FileInputStream(file)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            int read;
            while ((read = in.read(buffer)) > 0) {
                out.write(buffer, 0, read);
            }
            return new JSONObject(out.toString("UTF-8"));
        } catch (Exception e) {
            return null;
        }
    }

    /** Today's entry, or null if the app has not been opened for over four weeks. */
    static JSONObject today(JSONObject schedule) {
        if (schedule == null) {
            return null;
        }
        JSONObject days = schedule.optJSONObject("days");
        if (days == null) {
            return null;
        }
        String key = new SimpleDateFormat("yyyy-MM-dd", Locale.US).format(new Date());
        return days.optJSONObject(key);
    }

    /** Reschedules the daily reminder and redraws the home-screen widget. */
    static void apply(Context context) {
        scheduleNextReminder(context);
        ProgressWidget.updateAll(context);
    }

    static void scheduleNextReminder(Context context) {
        AlarmManager alarms = (AlarmManager) context.getSystemService(Context.ALARM_SERVICE);
        if (alarms == null) {
            return;
        }
        PendingIntent pending = PendingIntent.getBroadcast(
                context, 1, new Intent(context, ReminderReceiver.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        JSONObject schedule = load(context);
        if (schedule == null || !schedule.optBoolean("enabled", false)) {
            alarms.cancel(pending);
            return;
        }
        Calendar next = Calendar.getInstance();
        next.set(Calendar.HOUR_OF_DAY, schedule.optInt("hour", 19));
        next.set(Calendar.MINUTE, schedule.optInt("minute", 0));
        next.set(Calendar.SECOND, 0);
        next.set(Calendar.MILLISECOND, 0);
        if (!next.after(Calendar.getInstance())) {
            next.add(Calendar.DAY_OF_YEAR, 1);
        }
        // Inexact on purpose: a reminder a few minutes late needs no special permission.
        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.getTimeInMillis(), pending);
    }
}
