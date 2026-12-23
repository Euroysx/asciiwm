// Runs on the build machine: draws the letters the scenes need and prints them as C.
// A browser has neither cairo nor this font, so web/cairo/cairo.h reads these instead.
#include <cairo/cairo.h>
#include <math.h>
#include <stdio.h>

static void pixels(cairo_surface_t *s, int w, int h) {
    cairo_surface_flush(s);
    for (int j = 0; j < h; j++)
        for (int i = 0; i < w; i++)
            printf("%d,", cairo_image_surface_get_data(s)[j * cairo_image_surface_get_stride(s) + i]);
}
int main(void) {
    printf("static const unsigned char baked_mono[95][84] = {\n");
    for (int k = 32; k < 127; k++) {
        cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, 7, 12);
        cairo_t *cr = cairo_create(s);
        cairo_select_font_face(cr, "DejaVu Sans Mono", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        cairo_set_font_size(cr, 11);
        cairo_move_to(cr, 0, 10);
        cairo_show_text(cr, (char[]){k, 0});
        printf("{");
        pixels(s, 7, 12);
        printf("},\n");
        cairo_destroy(cr);
        cairo_surface_destroy(s);
    }
    cairo_surface_t *s = cairo_image_surface_create(CAIRO_FORMAT_A8, 600, 120);
    cairo_t *cr = cairo_create(s);
    cairo_select_font_face(cr, "DejaVu Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 100);
    cairo_text_extents_t e;
    cairo_text_extents(cr, "CASTLE", &e);
    int w = ceil(e.width) + 2, h = ceil(e.height) + 2;
    cairo_move_to(cr, 1 - e.x_bearing, 1 - e.y_bearing);
    cairo_show_text(cr, "CASTLE");
    printf("};\n#define WORD_W %d\n#define WORD_H %d\n", w, h);
    printf("static const double word_box[4] = {%f, %f, %f, %f};\n", e.x_bearing, e.y_bearing, e.width, e.height);
    printf("static const unsigned char baked_word[] = {");
    pixels(s, w, h);
    printf("};\n");
    return cairo_status(cr);
}
