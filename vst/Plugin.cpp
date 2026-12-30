#include "DistrhoPlugin.hpp"
#include <lv2/core/lv2.h>
#include <algorithm>

START_NAMESPACE_DISTRHO
// Control ports after the four audio ones: eight inputs, then the results.
static constexpr unsigned kParameters = 27;
// Link the same processor statically. No LV2 installation or nested host is needed.
class Plettro final : public Plugin {
    const LV2_Descriptor* const dsp = lv2_descriptor(0);
    LV2_Handle instance = nullptr;
    float values[kParameters] = {};

    void sampleRateChanged(double rate) override {
        if (instance) dsp->cleanup(instance);
        instance = dsp->instantiate(dsp,rate,"",nullptr);
        if (!instance) return;
        for (unsigned i=0;i<kParameters;i++) dsp->connect_port(instance,i+4,values+i);
        activate();
    }
    void activate() override {
        if (instance) dsp->activate(instance);
    }
    const char* getLabel() const override { return "Plettro"; }
    const char* getDescription() const override { return "Allena la precisione delle pennate: misura anticipo e ritardo sul clic, senza cambiare il suono."; }
    const char* getMaker() const override { return "Fabrizio's Guitar Space - Guido Rizzi"; }
    const char* getLicense() const override { return "GPL-3.0-only"; }
    uint32_t getVersion() const override { return d_version(0,3,5); }
    void initParameter(uint32_t i, Parameter& p) override {
        switch (i) {
#include "ports.inc"
        }
    }
    float getParameterValue(uint32_t i) const override {return values[i];}
    void setParameterValue(uint32_t i,float value) override {if(i<8) values[i]=value;}
    void run(const float** in,float** out,uint32_t frames) override {
        for(unsigned i=0;i<2;i++){
            if(!instance) {std::copy_n(in[i],frames,out[i]);continue;}
            dsp->connect_port(instance,i,const_cast<float*>(in[i]));
            dsp->connect_port(instance,i+2,out[i]);
        }
        if(instance) dsp->run(instance,frames);
    }
public:
    Plettro():Plugin(kParameters,0,0) {
        for(unsigned i=0;i<8;i++){
            Parameter p;
            initParameter(i,p);
            values[i]=p.ranges.def;
        }
        sampleRateChanged(getSampleRate());
    }
    ~Plettro() override {if(instance) dsp->cleanup(instance);}
};
Plugin* createPlugin(){return new Plettro;}
END_NAMESPACE_DISTRHO
