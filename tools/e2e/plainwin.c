/* Test stand-in for another program (browser, Discord): a normal window with
 * the given title that takes the focus when activated.
 * usage: plainwin TITLE SECONDS */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    Display *d = XOpenDisplay(NULL);
    if (!d) return 1;
    int s = DefaultScreen(d);
    Window w = XCreateSimpleWindow(d, RootWindow(d, s), 200, 200, 800, 600, 0, 0, 0xe0e0e0);
    XStoreName(d, w, argv[1]);
    /* a real program has a WM_CLASS; without one the focus watcher reports
     * "unknown" (like a Wayland window) and auto hide keeps the overlay */
    XClassHint ch = {"other-program", "Other-program"};
    XSetClassHint(d, w, &ch);
    XMapWindow(d, w);
    XFlush(d);
    time_t end = time(NULL) + atoi(argv[2]);
    XEvent ev;
    while (time(NULL) < end) {
        while (XPending(d)) XNextEvent(d, &ev);
        usleep(20000);
    }
    return 0;
}
