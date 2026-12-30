#pragma once
#include <cairo/cairo.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
enum { RUN=4, BPM, DIV, LOOP, GAIN, SENSE, CLICK, GUIDE, OFFSET,
       PHASE, BAR, SCORE, DELTA, GOOD, MISS, EXTRA, HITS, PORTS };
enum { W=560, H=336, WHITE=0xf5f6fa, MUTED=0xabb6c9, GREEN=0x65e3b2,
       GOLD=0xffc073, BG=0x101722, CARD=0x1b2535 };
typedef struct {
    float v[PORTS];
    int focus, en;
} Panel;
static const char *names_en[]={"Tempo","Subdivision","Duration","Signal","Sensitivity","Click","Guide","Offset"};
static const char *names[] = {"Tempo", "Suddivisione", "Durata", "Segnale",
                               "Sensibilità", "Clic", "Guida", "Offset"};
static const char *division_en[]={"Quarter","Eighth","16th","Triplets","Sextuplets"};
static const char *division[] = {"Quarti","Ottavi","Sedicesimi","Terzine","Sestine"};
static const int lower[] = {0,40,0,0,0,0,0,0,-200};
static const int upper[] = {1,200,4,1,1,2,100,100,500};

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
static void label(cairo_t *c,int x,int y,int size,int rgb,const char *s,int center) {
    cairo_select_font_face(c,"DejaVu Sans",CAIRO_FONT_SLANT_NORMAL,
                           size>=14 ? CAIRO_FONT_WEIGHT_BOLD : CAIRO_FONT_WEIGHT_NORMAL);
    cairo_set_font_size(c,size);
    cairo_text_extents_t e;
    cairo_text_extents(c,s,&e);
    color(c,rgb);
    cairo_move_to(c,center ? x-e.x_advance/2 : x,y);
    cairo_show_text(c,s);
}
static int bounded(int v,int lo,int hi) {return v<lo ? lo : v>hi ? hi : v;}
static void paint(Panel *u,cairo_t *c) {
    const float *v=u->v;
    const int en=u->en;
    const char *sensitivity[] = {en?"High":"Alta",en?"Medium":"Media",en?"Low":"Bassa"};
    char buf[64];
    color(c,BG); cairo_paint(c);
    label(c,17,34,22,WHITE,"Plettro",0);
    box(c,119,10,75,34,8,CARD);
    box(c,en?157:121,12,35,30,7,u->focus==3?WHITE:GREEN);
    label(c,138,32,14,en?MUTED:BG,"IT",1);
    label(c,174,32,14,en?BG:MUTED,"EN",1);
    const char *state[]={en?"Ready":"Pronto",en?"Count-in":"Preconteggio","",en?"Finished":"Concluso",en?"Stopped":"Fermo"};
    int phase=bounded((int)v[PHASE],0,4);
    if(phase==2) snprintf(buf,sizeof buf,en?"Bar %.0f%s":"Battuta %.0f%s",v[BAR],v[LOOP]?"":" / 16");
    else snprintf(buf,sizeof buf,"%s",state[phase]);
    label(c,312,32,14,GREEN,buf,1);
    int stop=v[RUN] && phase!=3;
    int bg=stop ? GOLD : GREEN;
    box(c,431,10,113,34,8,u->focus==RUN ? WHITE : bg);
    label(c,487,32,14,BG,stop?(en?"Stop":"Ferma"):v[RUN]?(en?"Done":"Fine"):(en?"Start":"Avvia"),1);
    box(c,16,54,528,133,12,CARD);
    label(c,34,78,12,MUTED,en?"ACCURACY":"PRECISIONE",0);
    snprintf(buf,sizeof buf,"%.0f%%",v[SCORE]);
    label(c,32,121,36,GREEN,buf,0);
    label(c,346,77,12,MUTED,en?"EARLY                              LATE":"ANTICIPO                         RITARDO",1);
    double d=v[DELTA];
    box(c,182,96,328,4,2,0x40516a);
    box(c,345,88,2,20,1,WHITE);
    if(v[HITS]>0) {
        box(c,340+bounded((int)round(d*2),-164,164),92,12,12,6,GOLD);
        snprintf(buf,sizeof buf,"%+.1f ms",d);
    } else strcpy(buf,"—");
    label(c,346,127,16,WHITE,buf,1);
    box(c,32,138,496,1,0,0x354258);
    const char *keys[]={en?"On time":"A tempo",en?"Missed":"Mancanti","Extra"};
    for(int i=0;i<3;i++){
        snprintf(buf,sizeof buf,"%s   %.0f",keys[i],v[GOOD+i]);
        label(c,104+176*i,169,14,WHITE,buf,1);
    }
    for(int i=0;i<8;i++){
        int x=16+134*(i%4), y=211+65*(i/4), p=BPM+i, n=(int)v[p];
        label(c,x+63,y-5,12,MUTED,en?names_en[i]:names[i],1);
        box(c,x,y,126,40,8,u->focus==p ? 0x375667 : CARD);
        label(c,x+13,y+25,14,GREEN,"−",1);
        label(c,x+113,y+25,14,GREEN,"+",1);
        switch(p) {
        case DIV: strcpy(buf,(en?division_en:division)[bounded(n,0,4)]); break;
        case LOOP: strcpy(buf,n?(en?"Loop":"Continua"):(en?"16 bars":"16 batt.")); break;
        case GAIN: strcpy(buf,n?(en?"Distorted":"Distorto"):(en?"Clean":"Pulito")); break;
        case SENSE: strcpy(buf,sensitivity[bounded(n,0,2)]); break;
        default: snprintf(buf,sizeof buf,p==BPM?"%d BPM":p==OFFSET?"%+d ms":"%d%%",n);
        }
        label(c,x+63,y+25,strlen(buf)>8?12:14,WHITE,buf,1);
    }
}

static inline int adjust(Panel *u,int p,int step) {
    u->focus=p;
    if(p==3){u->en=!u->en;return 0;}
    int value=bounded((int)u->v[p]+step,lower[p-RUN],upper[p-RUN]);
    if(p==RUN || p==LOOP || p==GAIN) value=!u->v[p];
    u->v[p]=(float)value;
    return p;
}
static inline int pointer_event(Panel *u,int mx,int my,int button,int large) {
    int x=mx-16,y=my-211;
    if(my>=10 && my<44 && button==1) {
        if(mx>=119 && mx<194){u->en=mx>=157;u->focus=3;return 0;}
        if(mx>=431 && mx<544)return adjust(u,RUN,1);
    }
    if(x<0 || x>=528 || x%134>=126 || y<0 || y>=130 || y%65>=40)return -1;
    int p=BPM+y/65*4+x/134;
    int sign=button==4?1:button==5?-1:x%134<63?-1:1;
    return adjust(u,p,sign*(large && upper[p-RUN]>10?10:1));
}
