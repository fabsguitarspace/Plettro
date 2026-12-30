#include <lv2/ui/ui.h>
#include <cairo/cairo-xlib.h>
#include <X11/keysym.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "panel.h"
typedef struct {
    Display *display;
    Window window;
    cairo_surface_t *surface;
    LV2UI_Write_Function write;
    LV2UI_Controller host;
    Panel panel;
    int dirty;
} UI;
#ifdef PREVIEW
int main(int argc,char **argv){
    Panel u={.en=argc>2,.v={[RUN]=1,96,1,0,6,70,30,0,2,8,90,-12.4,54,2,1,59,30.4,0.65,-0.43,59,-3.6,150,25,128,-14.2,-9.6,0}};
    cairo_surface_t *s=cairo_image_surface_create(CAIRO_FORMAT_RGB24,W*2,H*2);
    cairo_t *c=cairo_create(s);
    cairo_scale(c,2,2);
    if(argc>3){
        u.v[RUN]=0;
        for(int i=PHASE;i<PORTS;i++)u.v[i]=0;
        panel_init(&u);
        if(argc>4){u.v[LEVEL]=-1;u.v[PEAK]=.2;u.v[CLIP]=1;u.v[TRIM]=-30;u.focus=TRIM;}
    }else{
        u.count=58;
        for(unsigned i=0;i<u.count;i++){
            u.points[i].beat=i*.5;
            u.points[i].delta=16*sin(i*1.7)+(i%11==0?40:0);
        }
    }
    paint(&u,c);
    cairo_destroy(c);
    int result=cairo_surface_write_to_png(s,argv[1]);
    cairo_surface_destroy(s);
    return result;
}
#endif
#ifndef PREVIEW
static void notify(UI *u,int p){
    if(p>0)u->write(u->host,p,sizeof(float),0,&u->panel.v[p]);
    u->dirty=1;
}
static int idle(LV2UI_Handle handle) {
    UI *u=handle;
    while(XPending(u->display)){
        XEvent e;
        XNextEvent(u->display,&e);
        if(e.type==Expose) u->dirty=1;
        if(e.type==ButtonPress){
            XButtonEvent b=e.xbutton;
            u->panel.now=(unsigned)b.time;
            int p=pointer_event(&u->panel,b.x,b.y,b.button,b.state&ShiftMask);
            if(p<0)continue;
            XSetInputFocus(u->display,u->window,RevertToParent,CurrentTime);
            notify(u,p);
        }
        if(e.type==ButtonRelease && e.xbutton.button==1)u->panel.drag=0;
        if(e.type==MotionNotify){
            int p=pointer_drag(&u->panel,e.xmotion.y);
            if(p>0)notify(u,p);
        }
        if(e.type==KeyPress){
            KeySym k=XLookupKeysym(&e.xkey,0);
            int p=u->panel.focus ? u->panel.focus : RUN;
            if(k==XK_Tab){
                u->panel.focus=next_focus(p,e.xkey.state&ShiftMask);
                u->dirty=1;
            }else if(k==XK_space || k==XK_Return || k==XK_Right || k==XK_Up) notify(u,adjust(&u->panel,p,1));
            else if(k==XK_Left || k==XK_Down) notify(u,adjust(&u->panel,p,-1));
        }
    }
    if(u->dirty){
        cairo_t *c=cairo_create(u->surface);
        cairo_push_group(c);
        paint(&u->panel,c);
        cairo_pop_group_to_source(c);
        cairo_paint(c);
        cairo_destroy(c);
        cairo_surface_flush(u->surface);
        XFlush(u->display);
        u->dirty=0;
    }
    return 0;
}
static LV2UI_Handle create(const LV2UI_Descriptor *desc,const char *uri,const char *path,
        LV2UI_Write_Function write,LV2UI_Controller host,LV2UI_Widget *widget,
        const LV2_Feature *const *features) {
    (void)desc; (void)path;
    if(strcmp(uri,"urn:fabsguitarspace:plettro")) return NULL;
    Window parent=0;
    LV2UI_Resize *resize=NULL;
    for(;*features;features++){
        if(!strcmp((*features)->URI,LV2_UI__parent)) parent=(Window)(uintptr_t)(*features)->data;
        if(!strcmp((*features)->URI,LV2_UI__resize)) resize=(*features)->data;
    }
    if(!parent) return NULL;
    UI *u=calloc(1,sizeof *u);
    if(!u) return NULL;
    Display *d=u->display=XOpenDisplay(NULL);
    if(!d){free(u);return NULL;}
    panel_init(&u->panel);
    u->host=host; u->write=write; u->dirty=1;
    u->window=XCreateSimpleWindow(d,parent,0,0,W,H,0,0,BG);
    XSelectInput(d,u->window,ExposureMask|ButtonPressMask|ButtonReleaseMask|Button1MotionMask|KeyPressMask);
    u->surface=cairo_xlib_surface_create(d,u->window,DefaultVisual(d,DefaultScreen(d)),W,H);
    *widget=(LV2UI_Widget)(uintptr_t)u->window;
    if(resize) resize->ui_resize(resize->handle,W,H);
    XMapWindow(d,u->window);
    XFlush(d);
    return u;
}
static void cleanup(LV2UI_Handle handle){
    UI *u=handle;
    cairo_surface_destroy(u->surface);
    XDestroyWindow(u->display,u->window);
    XCloseDisplay(u->display);
    free(u);
}
static void port_event(LV2UI_Handle handle,uint32_t port,uint32_t size,uint32_t format,const void *data){
    UI *u=handle;
    if(port<RUN || port>=PORTS || format || size!=sizeof(float)) return;
    float value=*(const float*)data;
    if(isfinite(value) && value!=u->panel.v[port]){u->panel.v[port]=value;u->dirty=1;}
}
static const void *extension(const char *uri){
    static const LV2UI_Idle_Interface iface={idle};
    return strcmp(uri,LV2_UI__idleInterface) ? NULL : &iface;
}
LV2_SYMBOL_EXPORT const LV2UI_Descriptor *lv2ui_descriptor(uint32_t index){
    static const LV2UI_Descriptor desc={"urn:fabsguitarspace:plettro#ui",create,cleanup,port_event,extension};
    return index ? NULL : &desc;
}
#endif
