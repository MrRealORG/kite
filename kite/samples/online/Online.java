package dev.example.online;
import android.app.Activity;
import android.view.View;
import android.widget.*;
import java.net.URL;
import java.io.*;

public class Online extends Activity implements View.OnClickListener, Runnable {
    TextView label;
    String result;
    public void onCreate(android.os.Bundle b){
        super.onCreate(b);
        LinearLayout root=new LinearLayout(this);
        root.setOrientation(1);
        label=new TextView(this);
        label.setText("GitHub Zen");
        label.setTextSize(24);
        root.addView(label);
        Button button=new Button(this);
        button.setText("Get a quote");
        button.setOnClickListener(this);
        root.addView(button);
        setContentView(root);
    }
    public void onClick(View view){ new Thread(this).start(); }
    public void run(){
        try {
            URL url=new URL("https://api.github.com/zen");
            BufferedReader reader=new BufferedReader(new InputStreamReader(url.openStream()));
            result=reader.readLine();
            reader.close();
        } catch(IOException e){ result="Offline"; }
        label.post(new Update());
    }
    class Update implements Runnable {
        public void run(){ label.setText(result); }
    }
}
