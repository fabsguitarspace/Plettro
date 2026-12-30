// Exercise the exported LV2 ABI, including in-place processing and odd buffers.
#include <lv2/core/lv2.h>
#include <assert.h>
#include "load.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

static void check(const LV2_Descriptor *d,int rate,int loop){
    const LV2_Feature *features[]={NULL};
    LV2_Handle p=d->instantiate(d,rate,"./",features);
    assert(p);
    float l[257]={.25f},r[257]={-.25f};
    float v[31]={[4]=0,200,0,loop,0,50,0,0};
    for(int i=0;i<4;i++)d->connect_port(p,i,i%2?r:l);
    for(int i=4;i<31;i++)d->connect_port(p,i,v+i);
    d->activate(p);
    d->run(p,0);
    d->run(p,1);
    assert(l[0]==.25f && r[0]==-.25f);
    // Opposite channels cancel in the detector, not in the meter. No exercise runs.
    assert(!v[12] && fabs(v[28]+12.04)<.01 && fabs(v[29]+12.04)<.01 && !v[30]);
    v[4]=1;
    int beat=rate*3/10;
    for(int j=0;j<beat*72;j+=257){
        for(int i=0;i<257;i++){
            int t=i+j;
            int k=t%beat;
            l[i]=r[i]=t>=4*beat && k<rate/20 ? .4*cos(2*M_PI*220*k/rate)*exp(-150.*k/rate):0.;
        }
        d->run(p,257);
        if(!j)assert(l[0]>.4f);
        for(int i=0;i<257;i++)assert(isfinite(l[i]) && l[i]==r[i]);
    }
    printf("%d Hz loop=%d phase=%.0f score=%.0f good=%.0f missed=%.0f extra=%.0f\n",
           rate,loop,v[12],v[14],v[16],v[17],v[18]);
    assert(v[12]==(loop?2:3) && v[14]==100 && v[16]==64 && !v[17] && !v[18]);
    assert(v[23]==64 && fabs(v[24])<25 && v[25]==150 && v[26]==25 && v[27]==64);
    v[4]=0;
    d->run(p,128);
    v[4]=1; v[6]=4; v[9]=0; v[10]=50;
    memset(l,0,sizeof l);memset(r,0,sizeof r);
    d->run(p,257);
    assert(l[0]>.3 && v[12]==1 && v[14]==0 && v[19]==0);
    // Clip lights up, the peak holds, then everything falls back to silence.
    v[4]=0;
    r[3]=-1;
    d->run(p,257);
    assert(v[28]==0 && v[29]==0 && v[30]==1);
    memset(l,0,sizeof l);memset(r,0,sizeof r);
    for(int j=0;j<rate/2;j+=257){d->run(p,257);memset(l,0,sizeof l);memset(r,0,sizeof r);}
    assert(v[28]<-14 && v[28]>-18 && v[29]==0 && v[30]==1);
    for(int j=0;j<rate*5;j+=257)d->run(p,257);
    assert(v[28]==-60 && v[29]==-60 && !v[30]);
    // Quiet picking: only the input gain makes it audible to Plettro, and the
    // output stays identical to the input at any setting.
    for(int gain=-30;gain<=30;gain+=30){
        v[4]=0;
        d->run(p,257);
        v[4]=1; v[5]=200; v[6]=0; v[7]=0; v[8]=gain; v[9]=v[10]=0;
        float top=-60;
        for(int j=0;j<beat*72;j+=257){
            float in[257];
            for(int i=0;i<257;i++){
                int t=i+j,k=t%beat;
                in[i]=t>=4*beat && k<rate/20 ? .0008*cos(2*M_PI*220*k/rate)*exp(-150.*k/rate):0.;
            }
            memcpy(l,in,sizeof in);memcpy(r,in,sizeof in);
            d->run(p,257);
            assert(!memcmp(l,in,sizeof in) && !memcmp(r,in,sizeof in));
            top=fmaxf(top,v[28]);
        }
        printf("%d Hz gain=%+d good=%.0f extra=%.0f level=%.1f\n",rate,gain,v[16],v[18],top);
        assert(gain==30 ? v[16]==64 && !v[18] : !v[16]);
        assert(gain<=0 ? top==-60 : fabs(top+31.9)<.5);
    }
    // Less gain lowers the meter, not the warning about the source.
    v[8]=-30;
    // The meter falls 32 dB per second from the level reached at +30.
    for(int j=0;j<rate*3;j+=257){for(int i=0;i<257;i++)l[i]=1;d->run(p,257);}
    assert(fabs(v[28]+30)<.1 && v[30]==1);
    d->cleanup(p);
}
int main(int argc,char **argv){
    assert(argc==2);
    void *lib=dlopen(argv[1],RTLD_NOW);
    if(!lib){puts(dlerror());return 1;}
    LV2_Descriptor_Function get=dlsym(lib,"lv2_descriptor");
    assert(get && !get(1) && !strcmp(get(0)->URI,"urn:fabsguitarspace:plettro"));
    check(get(0),44100,0);
    check(get(0),48000,1);
    check(get(0),96000,0);
    dlclose(lib);
}
