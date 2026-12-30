package org.telegram.loom.lab;

import android.app.Activity;
import android.content.Intent;
import android.os.Build;
import android.os.Process;
import android.os.SystemClock;
import android.os.Bundle;
import android.os.Debug;
import android.os.PowerManager;
import android.view.WindowManager;
import java.io.File;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import org.json.JSONObject;
import org.telegram.loom.android.LoomHostActivity;

public final class LabActivity extends LoomHostActivity {
    private final long created = SystemClock.elapsedRealtimeNanos();
    private final long createdCpu = Debug.threadCpuTimeNanos();
    private volatile long stopped;
    private volatile long resumed;
    private volatile long resumedCpu;

    public static final class Cycle extends Activity {
        @Override
        protected void onCreate(Bundle state) {
            super.onCreate(state);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            getWindow().getDecorView().postDelayed(() -> {
                if (getIntent().getBooleanExtra("restart", false)) {
                    startActivity(new Intent(this, LabActivity.class)
                        .putExtra("scene", getIntent().getStringExtra("scene")));
                }
                finish();
            }, 1600);
        }
    }

    public String labClock() {
        return Process.getStartElapsedRealtime() + " " + created + " " + createdCpu + " " + resumed + " "
            + resumedCpu + " " + stopped + " " + Process.myPid();
    }

    public String labCycle() {
        String scenes = getIntent().getStringExtra("scene");
        String next = scenes.equals("app-start") ? "app-start,cold,cached" : "app-start,warm,cached";
        boolean restart = !scenes.equals(next);
        runOnUiThread(() -> {
            startActivity(new Intent(this, Cycle.class).putExtra("restart", restart).putExtra("scene", next));
            if (restart) finish();
        });
        return "started";
    }

    @Override
    protected void onResume() {
        resumedCpu = Debug.threadCpuTimeNanos();
        resumed = SystemClock.elapsedRealtimeNanos();
        super.onResume();
    }

    @Override
    protected void onStop() {
        stopped = SystemClock.elapsedRealtimeNanos();
        super.onStop();
    }

    @Override
    protected void onCreate(Bundle state) {
        String scenes = getIntent().getStringExtra("scene");
        if (scenes == null) scenes = "list";
        try {
            Files.deleteIfExists(new File(getFilesDir(), "result.json").toPath());
            Files.write(new File(getFilesDir(), "scene").toPath(), scenes.getBytes(StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            throw new IllegalStateException(e);
        }
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    public String labMemory() {
        Debug.MemoryInfo info = new Debug.MemoryInfo();
        Debug.getMemoryInfo(info);
        HashMap<String, Long> values = new HashMap<>();
        for (String name : new String[]{"graphics", "java-heap", "native-heap", "stack", "code",
                                        "private-other", "system", "total-pss", "total-swap"}) {
            String value = info.getMemoryStat("summary." + name);
            if (value != null) values.put(name.replace('-', '_') + "_kib", Long.parseLong(value));
        }
        values.put("total_private_dirty_kib", (long)info.getTotalPrivateDirty());
        values.put("native_private_dirty_kib", (long)info.nativePrivateDirty);
        values.put("java_private_dirty_kib", (long)info.dalvikPrivateDirty);
        values.put("native_pss_kib", (long)info.nativePss);
        values.put("java_pss_kib", (long)info.dalvikPss);
        values.put("native_allocated_bytes", Debug.getNativeHeapAllocatedSize());
        values.put("native_free_bytes", Debug.getNativeHeapFreeSize());
        values.put("native_heap_bytes", Debug.getNativeHeapSize());
        return new JSONObject(values).toString();
    }

    public String labEnvironment() {
        float rate = getWindowManager().getDefaultDisplay().getRefreshRate();
        float thermal = Float.NaN;
        if (Build.VERSION.SDK_INT >= 30) {
            thermal = getSystemService(PowerManager.class).getThermalHeadroom(0);
        }
        return rate + " " + thermal;
    }
}
