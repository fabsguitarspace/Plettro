#pragma once
#include <cairo/cairo.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
enum { RUN=4, BPM, DIV, LOOP, TRIM, CLICK, GUIDE, OFFSET,
       PHASE, BAR, SCORE, DELTA, GOOD, MISS, EXTRA, HITS, POSITION, CURSOR, GUIDE_CURSOR, ELIGIBLE, MEAN, RANGE, LIMIT, TARGETS,
       LEVEL, PEAK, CLIP, PORTS };
enum { W=560, H=572, METER=397, CONTROLS=447,
       KNOB_X=38, KNOB_Y=411, KNOB_R=14, WHITE=0xf5f6fa, MUTED=0xabb6c9, GREEN=0x65e3b2,
       GOLD=0xffc073, BG=0x101722, CARD=0x1b2535, FACE=0x1e2327,
       DARK=0x101417, LIME=0xcbfa71, BLUE=0x71c4ff, ORANGE=0xff9b6b, LINE=0x495056 };
typedef struct {
    float v[PORTS];
    int focus, en, last_hits;
    // Knob drag: start height and value, time of the last press in ms.
    int drag, drag_y, drag_value;
    unsigned now, pressed;
    unsigned count;
    struct { double beat,delta; } points[512];
} Panel;
static const char *names_en[]={"Tempo","Subdivision","Duration","Click","Guide","Offset"};
static const char *names[] = {"Tempo", "Suddivisione", "Durata",
                               "Clic", "Guida", "Offset"};
static const char *division_en[]={"Quarter","Eighth","16th","Triplets","Sextuplets"};
static const char *division[] = {"Quarti","Ottavi","Sedicesimi","Terzine","Sestine"};
static const int lower[] = {0,40,0,0,-30,0,0,-200};
static const int upper[] = {1,200,4,1,30,100,100,500};
static const int controls[] = {BPM,DIV,LOOP,CLICK,GUIDE,OFFSET};
enum { CONTROL_COUNT=sizeof controls/sizeof *controls };
static inline void cell(int i,int *x,int *y,int *w) {
    *w=170;
    *x=16+i%3*179;
    *y=CONTROLS+65*(i/3);
}
static inline int low(int p) {return lower[p-RUN];}
static inline int high(int p) {return upper[p-RUN];}

static void color(cairo_t *c, int rgb) {
    cairo_set_source_rgb(c,(rgb>>16)/255.,((rgb>>8)&255)/255.,(rgb&255)/255.);
}
static void box(cairo_t *c,double x,double y,double w,double h,double r,int rgb) {
    color(c,rgb);
    cairo_new_sub_path(c);
    cairo_arc(c,x+w-r,y+r,r,-M_PI_2,0);
    cairo_arc(c,x+w-r,y+h-r,r,0,M_PI_2);
    cairo_arc(c,x+r,y+h-r,r,M_PI_2,M_PI);
    cairo_arc(c,x+r,y+r,r,M_PI,3*M_PI_2);
    cairo_close_path(c);
    cairo_fill(c);
}
// Verdana has the proportions of DejaVu Sans and comes with both systems.
#if defined(_WIN32) || defined(__APPLE__)
#define FONT "Verdana"
#else
#define FONT "DejaVu Sans"
#endif
static void label(cairo_t *c,int x,int y,int size,int rgb,const char *s,int center) {
    cairo_select_font_face(c,FONT,CAIRO_FONT_SLANT_NORMAL,
                           size>=14 ? CAIRO_FONT_WEIGHT_BOLD : CAIRO_FONT_WEIGHT_NORMAL);
    cairo_set_font_size(c,size);
    cairo_text_extents_t e;
    cairo_text_extents(c,s,&e);
    color(c,rgb);
    cairo_move_to(c,center<0 ? x-e.x_advance : center ? x-e.x_advance/2 : x,y);
    cairo_show_text(c,s);
}
static int bounded(int v,int lo,int hi) {return v<lo ? lo : v>hi ? hi : v;}
// Until the host sends the first values the input is silent, not at 0 dBFS.
static inline void panel_init(Panel *u) {u->v[LEVEL]=u->v[PEAK]=-60;}
static void input_meter(cairo_t *c,int gain,double level,double peak,int clip,int focus,int en) {
    enum { X=142, STEP=5 };
    char buf[32];
    double zero=-M_PI_2,angle=zero+gain*.75*M_PI/30;
    box(c,KNOB_X-KNOB_R,KNOB_Y-KNOB_R,2*KNOB_R,2*KNOB_R,KNOB_R,focus?0x375667:CARD);
    cairo_set_line_width(c,3);
    color(c,LINE);
    cairo_new_sub_path(c);
    cairo_arc(c,KNOB_X,KNOB_Y,KNOB_R,zero-.75*M_PI,zero+.75*M_PI);
    cairo_stroke(c);
    color(c,GREEN);
    cairo_new_sub_path(c);
    cairo_arc(c,KNOB_X,KNOB_Y,KNOB_R,fmin(zero,angle),fmax(zero,angle));
    cairo_stroke(c);
    color(c,WHITE);
    cairo_set_line_width(c,2);
    cairo_move_to(c,KNOB_X+4*cos(angle),KNOB_Y+4*sin(angle));
    cairo_line_to(c,KNOB_X+10*cos(angle),KNOB_Y+10*sin(angle));
    cairo_stroke(c);
    label(c,60,METER+10,12,MUTED,en?"Sensitivity":"Sensibilità",0);
    snprintf(buf,sizeof buf,gain?"%+d dB":"%d dB",gain);
    label(c,60,METER+26,12,WHITE,buf,0);
    for(int i=0;i<60;i++){
        int d=i-60;
        box(c,X+i*STEP,METER,STEP-2,10,1,level<=d?LINE:d>=-3?ORANGE:d>=-12?GOLD:LIME);
    }
    if(peak>-60)box(c,X+fmin(60,60+peak)*STEP-2,METER-2,2,14,0,WHITE);
    for(int d=-60;d<=0;d+=12){
        snprintf(buf,sizeof buf,"%d",d);
        label(c,X+(60+d)*STEP,METER+24,10,MUTED,buf,1);
    }
    if(clip)strcpy(buf,"CLIP");
    else if(peak<=-60)strcpy(buf,"< -60 dBFS");
    else snprintf(buf,sizeof buf,"%.1f dBFS",peak);
    label(c,530,METER+10,12,clip?ORANGE:WHITE,buf,-1);
}
static int timing_color(double d,double limit) {
    return fabs(d)<=limit ? LIME : d<0 ? BLUE : ORANGE;
}
static void paint(Panel *u,cairo_t *c) {
    const float *v=u->v;
    const int en=u->en;
    char buf[64];
    color(c,BG); cairo_paint(c);
    label(c,17,34,22,WHITE,"Plettro",0);
    box(c,119,10,75,34,8,CARD);
    box(c,en?157:121,12,35,30,7,u->focus==3?WHITE:GREEN);
    label(c,138,32,14,en?MUTED:BG,"IT",1);
    label(c,174,32,14,en?BG:MUTED,"EN",1);
    const char *state[]={en?"Ready":"Pronto",en?"Count-in":"Preconteggio","",en?"Finished":"Concluso",en?"Stopped":"Fermo"};
    int phase=bounded((int)v[PHASE],0,4);

    label(c,312,32,14,LIME,phase==2?(en?"Playing":"In corso"):state[phase],1);
    int stop=v[RUN] && phase!=3;
    int bg=stop ? GOLD : GREEN;
    box(c,431,10,113,34,8,u->focus==RUN ? WHITE : bg);
    label(c,487,32,14,BG,stop?(en?"Stop":"Ferma"):v[RUN]?(en?"Done":"Fine"):(en?"Start":"Avvia"),1);
    // Keep the control strip independent of the display area.
    box(c,16,54,528,333,12,FACE);
    int playing=phase==1 || phase==2;
    double beat=v[POSITION];
    int hits=(int)v[HITS],eligible=(int)v[ELIGIBLE];
    snprintf(buf,sizeof buf,en?"Bar %.0f%s":"Battuta %.0f%s",v[BAR],v[LOOP]?"":" / 16");
    label(c,30,75,13,MUTED,buf,0);
    for(int i=0;i<4;i++)
        box(c,30+i*127,84,119,4,2,playing && (int)floor(beat+4)%4==i?LIME:LINE);
    label(c,530,75,12,MUTED,en?"Visual oscillators":"Oscillatori visivi",-1);
    box(c,30,96,500,60,8,DARK);
    for(int i=0;i<2;i++){
        int y=112+i*28,tint=i?BLUE:LIME;
        label(c,40,y+4,12,tint,i?(en?"Attack guide":"Attacco guida"):(en?"Click":"Clic"),0);
        snprintf(buf,sizeof buf,"%.0f BPM",v[BPM]);
        label(c,482,y+4,12,MUTED,i?(en?division_en:division)[bounded((int)v[DIV],0,4)]:buf,1);
        box(c,138,y-1,284,2,0,LINE);
        for(int sign=-1;sign<=1;sign+=2)
            box(c,279+sign*142,y-4,2,8,0,LINE);
        color(c,tint);
        cairo_set_line_width(c,1);
        cairo_arc(c,280,y,9,0,2*M_PI);
        cairo_stroke(c);
        if(playing)box(c,275+142*v[CURSOR+i],y-5,10,10,5,tint);
    }
    box(c,280,99,1,54,0,WHITE);
    double d=v[DELTA],range=v[RANGE]>0?v[RANGE]:150,limit=v[LIMIT]>0?v[LIMIT]:25;
    if(hits) snprintf(buf,sizeof buf,"%+.1f ms",d); else strcpy(buf,"— ms");
    label(c,280,184,25,WHITE,buf,1);
    label(c,280,201,12,MUTED,en?"Play when the blue dot crosses the center":"Suona quando il punto azzurro attraversa il centro",1);
    double half=250*limit/range;
    box(c,280-half,209,half*2,32,4,0x30392f);
    for(int i=-10;i<=10;i++){
        int h=i%5?6:12;
        box(c,280+i*25,225-h,1,2*h,0,i?LINE:LIME);
    }
    if(hits)box(c,276+bounded((int)round(250*d/range),-250,250),211,8,28,4,timing_color(d,limit));
    snprintf(buf,sizeof buf,en?"Early  −%.0f ms":"In anticipo  −%.0f ms",range);
    label(c,30,256,12,BLUE,buf,0);
    snprintf(buf,sizeof buf,"±%.1f ms",limit);
    label(c,280,256,12,LIME,buf,1);
    snprintf(buf,sizeof buf,en?"+%.0f ms  Late":"+%.0f ms  In ritardo",range);
    label(c,530,256,12,ORANGE,buf,-1);
    label(c,30,277,13,WHITE,en?"Trend":"Andamento",0);
    snprintf(buf,sizeof buf,en?"Attacks  %d":"Attacchi  %d",hits);
    label(c,125,277,12,MUTED,buf,0);
    label(c,530,277,11,MUTED,en?"Late above  /  Early below":"Ritardo sopra  /  Anticipo sotto",-1);
    box(c,30,284,500,50,6,DARK);
    box(c,30,309-22*limit/range,500,44*limit/range,0,0x242b24);
    for(int i=1;i<16;i++)box(c,30+floor(i*31.25),284,1,50,0,0x343b40);
    box(c,30,309,500,1,0,LINE);
    // Keep the last sixteen bars of events received while the editor is open.
    if(!hits || hits<u->last_hits)u->count=0;
    if(hits && hits!=u->last_hits && (u->last_hits || hits==1 || playing)){
        int j=u->count++%512;
        u->points[j].beat=fmax(0,beat);
        u->points[j].delta=d;
    }
    u->last_hits=hits;
    double end=fmax(64,beat);
    for(unsigned i=0;i<u->count && i<512;i++){
        double x=u->points[i].beat+64-end,dy=u->points[i].delta;
        if(x>=0 && x<=64)box(c,28+x*500/64,307-bounded((int)round(dy*22/range),-22,22),4,4,2,timing_color(dy,limit));
    }
    if(phase==2)box(c,30+(beat+64-end)*500/64,284,1,50,0,WHITE);
    const char *keys[]={en?"Attack accuracy":"Precisione attacchi",en?"On time":"A tempo",en?"Missed / extra":"Mancanti / extra",en?"Mean offset":"Scarto medio"};
    for(int i=0;i<4;i++){
        int x=30+127*i;
        label(c,x,350,12,MUTED,keys[i],0);
        if(!eligible || (i==3 && v[MISS]>=eligible)) strcpy(buf,"—");
        else if(i==0)snprintf(buf,sizeof buf,"%.0f%%",v[SCORE]);
        else if(i==1)snprintf(buf,sizeof buf,"%.0f / %d",v[GOOD],eligible);
        else if(i==2)snprintf(buf,sizeof buf,"%.0f / %.0f",v[MISS],v[EXTRA]);
        else snprintf(buf,sizeof buf,"%+.1f ms",v[MEAN]);
        label(c,x,374,17,i?WHITE:LIME,buf,0);
    }
    input_meter(c,bounded((int)v[TRIM],low(TRIM),high(TRIM)),v[LEVEL],v[PEAK],v[CLIP]>0,u->focus==TRIM,en);
    for(int i=0;i<CONTROL_COUNT;i++){
        int x,y,w,p=controls[i],n=(int)v[p];
        cell(i,&x,&y,&w);
        label(c,x+w/2,y-5,12,MUTED,en?names_en[i]:names[i],1);
        box(c,x,y,w,40,8,u->focus==p ? 0x375667 : CARD);
        label(c,x+13,y+25,14,GREEN,"−",1);
        label(c,x+w-13,y+25,14,GREEN,"+",1);
        switch(p) {
        case DIV: strcpy(buf,(en?division_en:division)[bounded(n,0,4)]); break;
        case LOOP: strcpy(buf,n?(en?"Loop":"Continua"):(en?"16 bars":"16 batt.")); break;
        default: snprintf(buf,sizeof buf,p==BPM?"%d BPM":p==OFFSET?"%+d ms":"%d%%",n);
        }
        label(c,x+w/2,y+25,strlen(buf)>8?12:14,WHITE,buf,1);
    }
}

static inline int adjust(Panel *u,int p,int step) {
    u->focus=p;
    if(p==3){u->en=!u->en;return 0;}
    int value=bounded((int)u->v[p]+step,low(p),high(p));
    if(p==RUN || p==LOOP) value=!u->v[p];
    u->v[p]=(float)value;
    return p;
}
// Keyboard order: language, exercise, the input knob, the controls.
static inline int next_focus(int p,int back) {
    static const int order[]={3,RUN,TRIM,BPM,DIV,LOOP,CLICK,GUIDE,OFFSET};
    int n=sizeof order/sizeof *order,i=0;
    while(i<n-1 && order[i]!=p)i++;
    return order[(i+(back?n-1:1))%n];
}
// Vertical drag, three pixels per dB. Returns the changed port or -1.
static inline int pointer_drag(Panel *u,int my) {
    if(!u->drag)return -1;
    int value=bounded(u->drag_value+(u->drag_y-my)/3,low(TRIM),high(TRIM));
    if(value==(int)u->v[TRIM])return -1;
    u->v[TRIM]=(float)value;
    return TRIM;
}
static inline int pointer_event(Panel *u,int mx,int my,int button,int large) {
    if(my>=10 && my<44 && button==1) {
        if(mx>=119 && mx<194){u->en=mx>=157;u->focus=3;return 0;}
        if(mx>=431 && mx<544)return adjust(u,RUN,1);
    }
    if(mx>=16 && mx<120 && my>=390 && my<432) {
        if(button!=1)return adjust(u,TRIM,(button==4?1:button==5?-1:0)*(large?10:1));
        int twice=u->pressed && u->now-u->pressed<400;
        u->pressed=twice?0:u->now;
        u->focus=TRIM;
        u->drag=!twice;
        u->drag_y=my;
        u->drag_value=(int)u->v[TRIM];
        return twice ? adjust(u,TRIM,-u->drag_value) : 0;
    }
    for(int i=0;i<CONTROL_COUNT;i++){
        int x,y,w,p=controls[i];
        cell(i,&x,&y,&w);
        if(mx<x || mx>=x+w || my<y || my>=y+40)continue;
        int sign=button==4?1:button==5?-1:mx<x+w/2?-1:1;
        return adjust(u,p,sign*(large && high(p)>10?10:1));
    }
    return -1;
}
