// The Windows and macOS builds use a Cairo without PNG: Plettro draws everything
// and DPF only names this function.
#include <cairo.h>
#ifndef CAIRO_HAS_PNG_FUNCTIONS
static inline cairo_surface_t *cairo_image_surface_create_from_png_stream(cairo_read_func_t, void*) {
    return cairo_image_surface_create(CAIRO_FORMAT_INVALID,0,0);
}
#endif
