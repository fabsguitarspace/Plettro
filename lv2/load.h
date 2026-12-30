// The same library calls on the three systems, for the checks.
#ifdef _WIN32
#include <windows.h>
#define RTLD_NOW 0
#define dlopen(path,mode) ((void*)LoadLibraryA(path))
#define dlsym(lib,name) ((void*)GetProcAddress((HMODULE)(lib),name))
#define dlclose(lib) FreeLibrary((HMODULE)(lib))
#define dlerror() "LoadLibrary failed"
#else
#include <dlfcn.h>
#endif
