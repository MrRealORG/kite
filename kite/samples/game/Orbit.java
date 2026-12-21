package dev.example.game;
import android.app.Activity;
import android.os.Bundle;
import android.view.*;
import android.content.Context;
import android.graphics.*;
import android.media.*;

public class Orbit extends Activity {
    private Board board;
    public void onCreate(Bundle state) {
        super.onCreate(state);
        board = new Board(this);
        setContentView(board);
    }
    public boolean onKeyDown(int key, KeyEvent event) {
        if(key==KeyEvent.KEYCODE_SPACE || key==KeyEvent.KEYCODE_ENTER) board.hit();
        else if(key==KeyEvent.KEYCODE_DPAD_LEFT) board.move(-24,0);
        else if(key==KeyEvent.KEYCODE_DPAD_RIGHT) board.move(24,0);
        else if(key==KeyEvent.KEYCODE_DPAD_UP) board.move(0,-24);
        else if(key==KeyEvent.KEYCODE_DPAD_DOWN) board.move(0,24);
        else return super.onKeyDown(key,event);
        return true;
    }
    static class Board extends View {
        private Paint p = new Paint(1);
        private int x=240,y=380,tx=240,ty=380,points=0;
        private int pulse,burst,hitX,hitY;
        private ToneGenerator sound=new ToneGenerator(AudioManager.STREAM_MUSIC,35);
        public Board(Context c){super(c);}
        public void move(int dx,int dy) {
            x=Math.min(getWidth()-12,Math.max(12,x+dx));
            y=Math.min(getHeight()-12,Math.max(125,y+dy));
            invalidate();
        }
        public void hit() {
            int dx=x-tx,dy=y-ty;
            if(dx*dx+dy*dy<1600){
                points++;hitX=tx;hitY=ty;burst=16;
                tx=56+(points*127)%(getWidth()-112);
                ty=160+(points*183)%(getHeight()-240);
                sound.startTone(ToneGenerator.TONE_PROP_BEEP,65);
                invalidate();
            }
        }
        public boolean onTouchEvent(MotionEvent e){
            if(e.getAction()==0){x=(int)e.getX();y=(int)e.getY();hit();invalidate();}
            return true;
        }
        public void onDraw(Canvas c) {
            c.drawColor(0xff10192e);
            pulse=(pulse+1)%80;
            p.setColor(0xff40506a);
            for(int i=0;i<42;i++) {
                int sx=(i*i*23+47)%getWidth();
                int sy=132+(i*193)%(getHeight()-150);
                c.drawCircle(sx,sy,1+i%2,p);
            }
            p.setColor(0xff263453);
            c.drawLine(26,116,getWidth()-26,116,p);
            p.setColor(0xff192c48);
            c.drawCircle(getWidth()-18,getHeight()+55,190,p);
            p.setColor(0xff294266);
            c.drawCircle(getWidth()+24,getHeight()+76,204,p);
            p.setColor(0xff182741);
            c.drawCircle(getWidth()+36,getHeight()+100,206,p);
            p.setColor(0xff315064);
            c.drawCircle(tx,ty,52+Math.abs(pulse-40)/4,p);
            p.setColor(0xff10192e);
            c.drawCircle(tx,ty,50+Math.abs(pulse-40)/4,p);
            p.setColor(0xfff5f7ff);p.setTextSize(34);c.drawText("Orbit Tap",26,55,p);
            p.setColor(0xff62e6d2);c.drawText(Integer.toString(points),getWidth()-65,55,p);
            p.setTextSize(16);p.setColor(0xffc1cee9);c.drawText("Tap the target or aim with arrows and press Space",26,90,p);
            p.setColor(0xff193e52);c.drawCircle(tx,ty,51,p);
            p.setColor(0xff62e6d2);c.drawCircle(tx,ty,39,p);
            p.setColor(0xff10192e);c.drawCircle(tx,ty,23,p);
            p.setColor(0xffffc16d);c.drawCircle(x,y,9,p);
            p.setColor(0xffffedc5);c.drawCircle(x-2,y-3,3,p);
            if(burst>0){
                int r=84-burst*4;
                for(int i=-1;i<=1;i++)for(int j=-1;j<=1;j++){
                    if(i!=0 || j!=0)c.drawCircle(hitX+i*r,hitY+j*r,burst/3+1,p);
                }
                burst--;
            }
            postInvalidateOnAnimation();
        }
    }
}
