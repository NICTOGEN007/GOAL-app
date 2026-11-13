package dev.roadmap.tracker;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import org.json.JSONObject;

/** Fires once a day at the chosen time and shows that day's block, if there is one. */
public class ReminderReceiver extends BroadcastReceiver {
    private static final String CHANNEL = "daily";

    @Override
    public void onReceive(Context context, Intent intent) {
        try {
            JSONObject schedule = Schedule.load(context);
            if (schedule != null && schedule.optBoolean("enabled", false)) {
                JSONObject today = Schedule.today(schedule);
                if (today == null) {
                    show(context, context.getString(R.string.app_name), context.getString(R.string.reminder_stale));
                } else if (today.has("title")) {
                    // Rest days and exam weeks have no title, so nothing is shown.
                    show(context, today.optString("title"), today.optString("body"));
                }
            }
        } finally {
            Schedule.apply(context);
        }
    }

    private static void show(Context context, String title, String body) {
        NotificationManager manager = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        if (manager == null) {
            return;
        }
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL, context.getString(R.string.channel_daily), NotificationManager.IMPORTANCE_DEFAULT));
        PendingIntent open = PendingIntent.getActivity(
                context, 0, new Intent(context, MainActivity.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification notification = new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat)
                .setColor(0xFF7FA61A)
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(new Notification.BigTextStyle().bigText(body))
                .setContentIntent(open)
                .setAutoCancel(true)
                .build();
        // Without the notification permission this is silently dropped.
        manager.notify(1, notification);
    }
}
