#include "DistrhoUI.hpp"
#include "../lv2/panel.h"
START_NAMESPACE_DISTRHO
#include "portmap.inc"
class Editor final : public UI {
    Panel panel = {};
public:
    Editor() {panel_init(&panel);}
private:
    void onCairoDisplay(const DGL_NAMESPACE::CairoGraphicsContext& ctx) override {
        cairo_save(ctx.handle);
        cairo_scale(ctx.handle,double(getWidth())/W,double(getHeight())/H);
        paint(&panel,ctx.handle);
        cairo_restore(ctx.handle);
    }
    void parameterChanged(uint32_t i,float value) override {
        if(i<kParameters && panel.v[kPorts[i]]!=value){
            panel.v[kPorts[i]]=value;
            repaint();
        }
    }
    bool click(double x,double y,int button,bool large) {
        int p=pointer_event(&panel,int(x*W/getWidth()),int(y*H/getHeight()),button,large);
        if(p<0)return false;
        if(p)send(p);
        repaint();
        return true;
    }
    void send(int port) {
        for(unsigned i=0;i<kInputs;i++) if(int(kPorts[i])==port){
            editParameter(i,true);
            setParameterValue(i,panel.v[port]);
            editParameter(i,false);
        }
    }
    bool onMotion(const MotionEvent& e) override {
        int p=pointer_drag(&panel,int(e.pos.getY()*H/getHeight()));
        if(p>0){send(p);repaint();}
        return panel.drag;
    }
    bool onMouse(const MouseEvent& e) override {
        if(e.button==1 && !e.press)panel.drag=0;
        panel.now=e.time;
        return e.press && e.button==1 && click(e.pos.getX(),e.pos.getY(),1,e.mod & kModifierShift);
    }
    bool onScroll(const ScrollEvent& e) override {
        return click(e.pos.getX(),e.pos.getY(),e.delta.getY()>0?4:5,e.mod & kModifierShift);
    }
};
UI* createUI(){return new Editor;}
END_NAMESPACE_DISTRHO
