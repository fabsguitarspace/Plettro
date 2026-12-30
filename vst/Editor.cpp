#include "DistrhoUI.hpp"
#include "../lv2/panel.h"
START_NAMESPACE_DISTRHO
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
        if(i<PORTS-RUN && panel.v[RUN+i]!=value){
            panel.v[RUN+i]=value;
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
        editParameter(port-RUN,true);
        setParameterValue(port-RUN,panel.v[port]);
        editParameter(port-RUN,false);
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
