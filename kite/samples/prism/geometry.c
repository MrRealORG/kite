// Plain JNI integer calls. No NDK headers, Android services or pointers used.
__attribute__((visibility("default")))
int Java_dev_example_prism_Prism_advance(void* env,void* type,int previous,int speed){
 volatile int slot = previous;
 return (slot+speed)&1023;
}
__attribute__((visibility("default")))
int Java_dev_example_prism_Prism_shade(void* env,void* type,int face,int scale){
 volatile unsigned char slot = (face*scale+31)&255;
 return slot;
}
