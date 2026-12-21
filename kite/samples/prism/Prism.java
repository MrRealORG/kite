package dev.example.prism;
import android.app.Activity;
import android.opengl.GLSurfaceView;
import javax.microedition.khronos.opengles.GL10;
import javax.microedition.khronos.egl.EGLConfig;
import java.nio.*;

public class Prism extends Activity implements GLSurfaceView.Renderer {
    static { System.loadLibrary("geometry"); }
    static native int advance(int previous, int speed);
    static native int shade(int face, int scale);
    int angle;
    volatile int step=5;
    FloatBuffer vertices;
    ShortBuffer indices;

    public void onCreate(android.os.Bundle b) {
        super.onCreate(b);
        GLSurfaceView surface=new GLSurfaceView(this);
        surface.setRenderer(this);
        setContentView(surface);
    }
    public void onSurfaceCreated(GL10 gl,EGLConfig config) {
        float[] points={
            0.0000f,1.7500f,0.0000f,0.8800f,0.5500f,0.0000f,0.6223f,0.5500f,0.6223f,
            0.0000f,1.7500f,0.0000f,0.6223f,0.5500f,0.6223f,0.0000f,0.5500f,0.8800f,
            0.0000f,1.7500f,0.0000f,0.0000f,0.5500f,0.8800f,-0.6223f,0.5500f,0.6223f,
            0.0000f,1.7500f,0.0000f,-0.6223f,0.5500f,0.6223f,-0.8800f,0.5500f,0.0000f,
            0.0000f,1.7500f,0.0000f,-0.8800f,0.5500f,0.0000f,-0.6223f,0.5500f,-0.6223f,
            0.0000f,1.7500f,0.0000f,-0.6223f,0.5500f,-0.6223f,-0.0000f,0.5500f,-0.8800f,
            0.0000f,1.7500f,0.0000f,-0.0000f,0.5500f,-0.8800f,0.6223f,0.5500f,-0.6223f,
            0.0000f,1.7500f,0.0000f,0.6223f,0.5500f,-0.6223f,0.8800f,0.5500f,-0.0000f,
            0.8800f,0.5500f,0.0000f,0.6223f,0.5500f,0.6223f,1.0440f,-0.2400f,0.4324f,
            0.6223f,0.5500f,0.6223f,0.0000f,0.5500f,0.8800f,0.4324f,-0.2400f,1.0440f,
            0.0000f,0.5500f,0.8800f,-0.6223f,0.5500f,0.6223f,-0.4324f,-0.2400f,1.0440f,
            -0.6223f,0.5500f,0.6223f,-0.8800f,0.5500f,0.0000f,-1.0440f,-0.2400f,0.4324f,
            -0.8800f,0.5500f,0.0000f,-0.6223f,0.5500f,-0.6223f,-1.0440f,-0.2400f,-0.4324f,
            -0.6223f,0.5500f,-0.6223f,-0.0000f,0.5500f,-0.8800f,-0.4324f,-0.2400f,-1.0440f,
            -0.0000f,0.5500f,-0.8800f,0.6223f,0.5500f,-0.6223f,0.4324f,-0.2400f,-1.0440f,
            0.6223f,0.5500f,-0.6223f,0.8800f,0.5500f,-0.0000f,1.0440f,-0.2400f,-0.4324f,
            0.6223f,0.5500f,0.6223f,1.0440f,-0.2400f,0.4324f,0.4324f,-0.2400f,1.0440f,
            0.0000f,0.5500f,0.8800f,0.4324f,-0.2400f,1.0440f,-0.4324f,-0.2400f,1.0440f,
            -0.6223f,0.5500f,0.6223f,-0.4324f,-0.2400f,1.0440f,-1.0440f,-0.2400f,0.4324f,
            -0.8800f,0.5500f,0.0000f,-1.0440f,-0.2400f,0.4324f,-1.0440f,-0.2400f,-0.4324f,
            -0.6223f,0.5500f,-0.6223f,-1.0440f,-0.2400f,-0.4324f,-0.4324f,-0.2400f,-1.0440f,
            -0.0000f,0.5500f,-0.8800f,-0.4324f,-0.2400f,-1.0440f,0.4324f,-0.2400f,-1.0440f,
            0.6223f,0.5500f,-0.6223f,0.4324f,-0.2400f,-1.0440f,1.0440f,-0.2400f,-0.4324f,
            0.8800f,0.5500f,-0.0000f,1.0440f,-0.2400f,-0.4324f,1.0440f,-0.2400f,0.4324f,
            1.0440f,-0.2400f,0.4324f,0.4324f,-0.2400f,1.0440f,0.0000f,-1.8500f,0.0000f,
            0.4324f,-0.2400f,1.0440f,-0.4324f,-0.2400f,1.0440f,0.0000f,-1.8500f,0.0000f,
            -0.4324f,-0.2400f,1.0440f,-1.0440f,-0.2400f,0.4324f,0.0000f,-1.8500f,0.0000f,
            -1.0440f,-0.2400f,0.4324f,-1.0440f,-0.2400f,-0.4324f,0.0000f,-1.8500f,0.0000f,
            -1.0440f,-0.2400f,-0.4324f,-0.4324f,-0.2400f,-1.0440f,0.0000f,-1.8500f,0.0000f,
            -0.4324f,-0.2400f,-1.0440f,0.4324f,-0.2400f,-1.0440f,0.0000f,-1.8500f,0.0000f,
            0.4324f,-0.2400f,-1.0440f,1.0440f,-0.2400f,-0.4324f,0.0000f,-1.8500f,0.0000f,
            1.0440f,-0.2400f,-0.4324f,1.0440f,-0.2400f,0.4324f,0.0000f,-1.8500f,0.0000f,
        };
        vertices=ByteBuffer.allocateDirect(points.length*4).order(ByteOrder.nativeOrder()).asFloatBuffer();
        vertices.put(points);
        vertices.position(0);
        short[] order=new short[96];
        for(int i=0;i<96;i++) order[i]=(short)i;
        indices=ByteBuffer.allocateDirect(192).order(ByteOrder.nativeOrder()).asShortBuffer();
        indices.put(order);
        gl.glEnable(GL10.GL_DEPTH_TEST);
        gl.glEnableClientState(GL10.GL_VERTEX_ARRAY);
    }
    public void onSurfaceChanged(GL10 gl,int w,int h) {
        gl.glViewport(0,0,w,h);
        gl.glMatrixMode(GL10.GL_PROJECTION);
        gl.glLoadIdentity();
        gl.glFrustumf(-.632f,.632f,-1,1,2,20);
        gl.glMatrixMode(GL10.GL_MODELVIEW);
    }
    public void onDrawFrame(GL10 gl) {
        gl.glClearColor(.035f,.047f,.105f,1);
        gl.glClear(GL10.GL_COLOR_BUFFER_BIT|GL10.GL_DEPTH_BUFFER_BIT);
        gl.glLoadIdentity();
        gl.glTranslatef(0,0,-5);
        gl.glRotatef(19,0,0,1);
        gl.glRotatef(17,1,0,0);
        angle=advance(angle,step);
        gl.glRotatef(angle*.3515625f,0,1,0);
        gl.glVertexPointer(3,GL10.GL_FLOAT,0,vertices);
        for(int i=0;i<32;i++){
            float v=shade(i,79)/255f;
            if(i<8) gl.glColor4f(.39f+v*.5f,.8f+v*.2f,1,1);
            else if(i<24) gl.glColor4f(.08f+v*.38f,.23f+v*.58f,1,1);
            else gl.glColor4f(.26f+v*.49f,.08f+v*.14f,.56f+v*.44f,1);
            indices.position(i*3);
            gl.glDrawElements(GL10.GL_TRIANGLES,3,GL10.GL_UNSIGNED_SHORT,indices);
        }
    }
    public boolean onKeyDown(int code, android.view.KeyEvent e){
        if(code==62) step=-step;
        return true;
    }
}
