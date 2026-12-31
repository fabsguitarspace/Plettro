// Open the VST2 or LV2 window as a host does and save a picture of it.
#include "lv2/ui.h"
#include "lv2/options.h"
#include "lv2/urid.h"
#include "../lv2/load.h"
#include <map>
#include <set>
#include <string>
#include <vector>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "xaymar-vst2/vst.h"
#ifdef __APPLE__
#import <Cocoa/Cocoa.h>
#endif
enum { W=560, H=572 };
#define CHECK(x) do { if(!(x)){fprintf(stderr,"line %d: %s\n",__LINE__,#x);exit(1);} } while(0)
#ifdef __APPLE__
static NSWindow *window;
static void *open_window() {
    [NSApplication sharedApplication];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    window=[[NSWindow alloc] initWithContentRect:NSMakeRect(40,40,W,H) styleMask:NSWindowStyleMaskTitled
                             backing:NSBackingStoreBuffered defer:NO];
    [NSApp finishLaunching];
    [NSApp activateIgnoringOtherApps:YES];
    [window makeKeyAndOrderFront:nil];
    return (__bridge void*)[window contentView];
}
static void pump() {
    [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.02]];
}
static void describe(NSView *v,int depth) {
    NSRect f=[v frame];
    printf("%*s%s %.0f,%.0f %.0fx%.0f hidden=%d layer=%d\n",depth*2,"",[NSStringFromClass([v class]) UTF8String],
           f.origin.x,f.origin.y,f.size.width,f.size.height,[v isHiddenOrHasHiddenAncestor],[v layer]!=nil);
    for(NSView *child in [v subviews])describe(child,depth+1);
}
static size_t picture(const char *path) {
    printf("visible=%d scale=%.1f\n",[window isVisible],[window backingScaleFactor]);
    describe([window contentView],0);
    // The picture the system shows, next to the one the view draws.
    std::string screen="screencapture -x -o -l"+std::to_string((long)[window windowNumber])+" '"+path+".screen.png'";
    if(system(screen.c_str()))puts("no screen capture");
    NSView *v=[window contentView];
    NSBitmapImageRep *r=[v bitmapImageRepForCachingDisplayInRect:[v bounds]];
    [v cacheDisplayInRect:[v bounds] toBitmapImageRep:r];
    [[r representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:@(path) atomically:YES];
    std::set<unsigned> colors;
    for(int y=0;y<[r pixelsHigh];y++)for(int x=0;x<[r pixelsWide];x++) {
        NSUInteger p[5]={}; [r getPixel:p atX:x y:y]; colors.insert(p[0]<<16|p[1]<<8|p[2]);
    }
    // The dark background, whatever the color profile of the display.
    NSUInteger p[5]={}; [r getPixel:p atX:3 y:3];
    CHECK(p[0]<60 && p[1]<60 && p[2]<60);
    return colors.size();
}
#else
static HWND window;
static void *open_window() {
    WNDCLASSA c={}; c.lpfnWndProc=DefWindowProcA; c.lpszClassName="PlettroCheck"; RegisterClassA(&c);
    RECT r={0,0,W,H}; AdjustWindowRect(&r,WS_OVERLAPPEDWINDOW,0);
    window=CreateWindowA("PlettroCheck","Plettro check",WS_OVERLAPPEDWINDOW|WS_VISIBLE,40,40,
                         r.right-r.left,r.bottom-r.top,0,0,0,0);
    CHECK(window);
    return window;
}
static void pump() {
    MSG m; while(PeekMessage(&m,0,0,0,PM_REMOVE)){TranslateMessage(&m);DispatchMessage(&m);}
    Sleep(20);
}
static size_t picture(const char *path) {
    HWND view=GetWindow(window,GW_CHILD); CHECK(view && IsWindowVisible(view));
    HDC from=GetDC(view),to=CreateCompatibleDC(from);
    BITMAPINFO b={}; b.bmiHeader={sizeof(BITMAPINFOHEADER),W,-H,1,32,BI_RGB,W*H*4};
    unsigned *px; HBITMAP bmp=CreateDIBSection(to,&b,DIB_RGB_COLORS,(void**)&px,0,0);
    SelectObject(to,bmp); BitBlt(to,0,0,W,H,from,0,0,SRCCOPY); GdiFlush();
    BITMAPFILEHEADER f={0x4d42,DWORD(54+W*H*4),0,0,54};
    FILE *o=fopen(path,"wb"); CHECK(o); fwrite(&f,14,1,o); fwrite(&b.bmiHeader,40,1,o); fwrite(px,4,W*H,o); fclose(o);
    CHECK((px[3*W+3]&0xffffff)==0x101722);
    std::set<unsigned> colors; for(int i=0;i<W*H;i++)colors.insert(px[i]&0xffffff);
    return colors.size();
}
#endif
static intptr_t VST_FUNCTION_INTERFACE host(vst_effect*,VST_HOST_OPCODE op,int32_t,int64_t,const char*,float) {
    return op==1 ? 2400 : 0;
}
static LV2_URID map(LV2_URID_Map_Handle,const char *uri) {
    static std::map<std::string,LV2_URID> ids;
    auto i=ids.emplace(uri,ids.size()+1); return i.first->second;
}
static void write_port(LV2UI_Controller,uint32_t,uint32_t,uint32_t,const void*) {}
int main(int argc,char **argv) {
    CHECK(argc==4);
    void *lib=dlopen(argv[2],RTLD_NOW);
    if(!lib){fprintf(stderr,"%s\n",dlerror());return 1;}
    void *parent=open_window();
    size_t colors;
    if(!strcmp(argv[1],"vst2")) {
        auto entry=(vst_effect*(*)(vst_host_callback))dlsym(lib,"VSTPluginMain"); CHECK(entry);
        vst_effect *e=entry((vst_host_callback)host);
        CHECK(e && e->magic_number==VST_MAGICNUMBER && e->num_inputs==2 && e->num_outputs==2 && e->num_params==8);
        auto send=[&](int op,intptr_t n=0,void *p=0,float f=0){return e->control(e,(VST_EFFECT_OPCODE)op,0,n,p,f);};
        send(0); send(10,0,0,48000); send(11,256); send(12,1);
        std::vector<float> in(256),l(256),r(256);
        const float *ins[]={in.data(),in.data()}; float *outs[]={l.data(),r.data()};
        for(int n=0;n<200;n++) {
            for(int i=0;i<256;i++)in[i]=((n*256+i)%97-48)/200.f;
            e->process_float(e,ins,outs,256);
            CHECK(!memcmp(in.data(),l.data(),1024) && !memcmp(in.data(),r.data(),1024));
        }
        vst_rect *size=0; send(13,0,&size); CHECK(size && size->right==W && size->bottom==H);
        send(14,0,parent);
        for(int i=0;i<75;i++){send(19);pump();}
        colors=picture(argv[3]); send(15); send(12,0); send(1);
    } else {
        auto get=(LV2UI_DescriptorFunction)dlsym(lib,"lv2ui_descriptor"); CHECK(get && !get(1));
        const LV2UI_Descriptor *d=get(0); CHECK(!strcmp(d->URI,"urn:fabsguitarspace:plettro#ui"));
        LV2_URID_Map m={0,map}; LV2_Options_Option none={};
        LV2_Feature p={LV2_UI__parent,parent},u={LV2_URID__map,&m},o={LV2_OPTIONS__options,&none};
        const LV2_Feature *features[]={&p,&u,&o,0};
        LV2UI_Widget view; LV2UI_Handle ui=d->instantiate(d,"urn:fabsguitarspace:plettro","./",write_port,0,&view,features);
        CHECK(ui);
        const float ports[31]={0,0,0,0,1,96,1,0,6,70,30,0,1,8,90,-12,54,2,1,59,30,.5f,-.4f,59,-4,150,25,64,-14,-9,0};
        for(int i=4;i<31;i++)d->port_event(ui,i,4,0,ports+i);
        auto idle=(const LV2UI_Idle_Interface*)d->extension_data(LV2_UI__idleInterface); CHECK(idle);
        for(int i=0;i<75;i++){idle->idle(ui);pump();}
        colors=picture(argv[3]); d->cleanup(ui);
    }
    printf("%s window: %zu colors\n",argv[1],colors);
    CHECK(colors>50);
}
