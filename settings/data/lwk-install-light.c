/* The installer writes the names of the partitions in black, whatever the colors of its window are. On a dark one nobody
   can read them, and they are how you tell Windows from the free room. Loaded by lwk-install, it turns that black light. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>

/* How QColor looks inside: its kind, then 16 bits each for alpha, red, green, blue and nothing. */
struct color { int kind; unsigned short alpha, red, green, blue, rest; };

/* The programs that the installer starts do not need it, and the new system does not have it. */
__attribute__((constructor)) static void alone(void) { unsetenv("LD_PRELOAD"); }

/* QPainter::setPen(QColor const &) */
void _ZN8QPainter6setPenERK6QColor(void *painter, const struct color *color)
{
    static void (*real)(void *, const struct color *);
    static const struct color light = { 1, 0xffff, 0xf2f2, 0xeeee, 0xe6e6, 0 };
    if (!real)
        real = (void (*)(void *, const struct color *))dlsym(RTLD_NEXT, "_ZN8QPainter6setPenERK6QColor");
    int black = color->kind == 1 && color->alpha == 0xffff && !color->red && !color->green && !color->blue;
    real(painter, black ? &light : color);
}
