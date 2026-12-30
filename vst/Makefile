NAME = Plettro
FILES_DSP = Plugin.cpp
FILES_UI = Editor.cpp
UI_TYPE = cairo
# Windows and macOS builds use a work folder of their own.
PLETTRO_TARGET ?= ../lv2/target
PLETTRO_LIB ?= $(PLETTRO_TARGET)/release/libplettro_lv2.a
DPF_PATH = $(PLETTRO_TARGET)/DPF
DPF_BUILD_DIR = $(PLETTRO_TARGET)/vst-build
DPF_TARGET_DIR = $(PLETTRO_TARGET)/vst
include $(DPF_PATH)/Makefile.plugins.mk
EXTRA_DSP_LIBS += $(PLETTRO_LIB)
ifeq ($(WINDOWS),true)
EXTRA_DSP_LIBS += -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization
else ifneq ($(MACOS),true)
EXTRA_DSP_LIBS += -lpthread -ldl
endif
BUILD_CXX_FLAGS += -I$(DPF_BUILD_DIR)
.PHONY: lv2_window
lv2_window: $(lv2_ui)
