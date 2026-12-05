/* Reads the ARGB content of one of our windows through XComposite and prints
 * how its alpha channel looks: the most common alpha value of the
 * half-transparent pixels (the card background) and its share.
 * If old frames add up inside the window, this value climbs from frame to frame
 * (e.g. 77 -> 130 -> 160 for 30 % opacity). The window is found by its exact
 * title; it is redirected on its own, so the result is the client's content as
 * the compositor gets it, independent of the window manager.
 * usage: alphaprobe <title or 0xXID> <interval_ms> <count> */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/Xcomposite.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static Window find(Display *d, Window w, const char *title) {
    char *name = NULL;
    if (XFetchName(d, w, &name) && name) {
        int hit = strcmp(name, title) == 0;
        XFree(name);
        if (hit) return w;
    }
    Window root, parent, *kids = NULL;
    unsigned int n = 0;
    if (!XQueryTree(d, w, &root, &parent, &kids, &n)) return 0;
    Window found = 0;
    for (unsigned int i = 0; i < n && !found; i++) found = find(d, kids[i], title);
    if (kids) XFree(kids);
    return found;
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    const char *title = argv[1];
    int interval = atoi(argv[2]), count = atoi(argv[3]);
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    int ev, er;
    if (!XCompositeQueryExtension(d, &ev, &er)) {
        fprintf(stderr, "no Composite extension\n");
        return 1;
    }
    Window w = strncmp(title, "0x", 2) == 0 ? (Window)strtoul(title, NULL, 16) : 0;
    for (int i = 0; i < 100 && !w; i++) {
        w = find(d, DefaultRootWindow(d), title);
        if (!w) usleep(100000);
    }
    if (!w) {
        fprintf(stderr, "window not found\n");
        return 1;
    }
    XCompositeRedirectWindow(d, w, CompositeRedirectAutomatic);
    XSync(d, False);
    for (int s = 0; s < count; s++) {
        XWindowAttributes a;
        if (!XGetWindowAttributes(d, w, &a) || a.map_state != IsViewable) {
            printf("%d unmapped\n", s);
            fflush(stdout);
            usleep(interval * 1000);
            continue;
        }
        Pixmap p = XCompositeNameWindowPixmap(d, w);
        XImage *img = XGetImage(d, p, 0, 0, a.width, a.height, AllPlanes, ZPixmap);
        if (!img) {
            printf("%d no image\n", s);
        } else {
            unsigned long hist[256] = {0}, semi = 0;
            for (int y = 0; y < a.height; y++)
                for (int x = 0; x < a.width; x++) {
                    unsigned long px = XGetPixel(img, x, y);
                    unsigned int al = a.depth == 32 ? (px >> 24) & 0xff : 255;
                    hist[al]++;
                    if (al > 0 && al < 255) semi++;
                }
            int mode = 1;
            for (int i = 1; i < 255; i++)
                if (hist[i] > hist[mode]) mode = i;
            printf("%d depth=%d visual=0x%lx size=%dx%d alpha_mode=%d share=%.2f transparent=%.2f opaque=%.2f\n", s,
                   a.depth, XVisualIDFromVisual(a.visual), a.width, a.height, mode, semi ? (double)hist[mode] / semi : 0.0,
                   (double)hist[0] / (a.width * a.height), (double)hist[255] / (a.width * a.height));
            XDestroyImage(img);
        }
        XFreePixmap(d, p);
        fflush(stdout);
        usleep(interval * 1000);
    }
    return 0;
}
