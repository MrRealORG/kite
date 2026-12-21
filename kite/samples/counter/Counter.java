package dev.example.counter;
import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.widget.TextView;
import android.content.SharedPreferences;

public class Counter extends Activity implements View.OnClickListener {
    private int count;
    private TextView value;
    private SharedPreferences prefs;

    public void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.activity);
        prefs = getPreferences(MODE_PRIVATE);
        count = prefs.getInt("count", 0);
        value = (TextView)findViewById(R.id.score);
        findViewById(R.id.add).setOnClickListener(this);
        render();
    }
    private void render() {
        value.setText(Integer.toString(count));
        prefs.edit().putInt("count", count).apply();
    }
    public void onClick(View v) { count++; render(); }
    public void reset(View v) { count = 0; render(); }
}
