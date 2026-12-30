NAME = Plettro
FILES_DSP = Plugin.cpp
FILES_UI = Editor.cpp
UI_TYPE = cairo
DPF_PATH = ../lv2/target/DPF
DPF_BUILD_DIR = ../lv2/target/vst-build
DPF_TARGET_DIR = ../lv2/target/vst
include $(DPF_PATH)/Makefile.plugins.mk
EXTRA_DSP_LIBS += ../lv2/target/release/libplettro_lv2.a -lpthread -ldl
BUILD_CXX_FLAGS += -I$(DPF_BUILD_DIR)
