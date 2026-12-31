// A touchpad that is not there, so the boot test can swipe with fingers.
// swipe <fingers> <up|down|left|right>
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

static int pad;

static void say(int type, int code, int value) {
    struct input_event e = {.type = type, .code = code, .value = value};
    if (write(pad, &e, sizeof e) != sizeof e) {
        perror("write");
        exit(1);
    }
}

static void axis(int code, int most, int per_mm) {
    struct uinput_abs_setup a = {.code = code, .absinfo = {.maximum = most, .resolution = per_mm}};
    ioctl(pad, UI_SET_ABSBIT, code);
    ioctl(pad, UI_ABS_SETUP, &a);
}

int main(int count, char **words) {
    int fingers = count > 1 ? atoi(words[1]) : 3;
    const char *way = count > 2 ? words[2] : "up";
    int dx = !strcmp(way, "right") - !strcmp(way, "left"), dy = !strcmp(way, "down") - !strcmp(way, "up");
    int keys[] = {BTN_LEFT, BTN_TOUCH, BTN_TOOL_FINGER, BTN_TOOL_DOUBLETAP, BTN_TOOL_TRIPLETAP, BTN_TOOL_QUADTAP};
    int tool[] = {BTN_TOOL_FINGER, BTN_TOOL_DOUBLETAP, BTN_TOOL_TRIPLETAP, BTN_TOOL_QUADTAP};
    if (fingers < 1 || fingers > 4) return 2;
    if ((pad = open("/dev/uinput", O_WRONLY)) < 0) {
        perror("uinput");
        return 1;
    }
    ioctl(pad, UI_SET_EVBIT, EV_KEY);
    ioctl(pad, UI_SET_EVBIT, EV_ABS);
    for (unsigned i = 0; i < sizeof keys / sizeof *keys; i++) ioctl(pad, UI_SET_KEYBIT, keys[i]);
    ioctl(pad, UI_SET_PROPBIT, INPUT_PROP_POINTER);
    ioctl(pad, UI_SET_PROPBIT, INPUT_PROP_BUTTONPAD);
    // As large as the one of a laptop: 100 by 60 millimetres.
    axis(ABS_X, 4000, 40);
    axis(ABS_Y, 2400, 40);
    axis(ABS_MT_POSITION_X, 4000, 40);
    axis(ABS_MT_POSITION_Y, 2400, 40);
    axis(ABS_MT_SLOT, 4, 0);
    axis(ABS_MT_TRACKING_ID, 65535, 0);
    struct uinput_setup s = {.id = {.bustype = BUS_I2C, .vendor = 0x1111, .product = 0x2222}, .name = "Test Touchpad"};
    if (ioctl(pad, UI_DEV_SETUP, &s) < 0 || ioctl(pad, UI_DEV_CREATE) < 0) {
        perror("create");
        return 1;
    }
    sleep(2);
    for (int step = 0; step <= 40; step++) {
        for (int f = 0; f < fingers; f++) {
            int x = 1100 + f * 700 + dx * step * 25, y = 1200 - dy * 500 + dy * step * 25;
            say(EV_ABS, ABS_MT_SLOT, f);
            if (!step) say(EV_ABS, ABS_MT_TRACKING_ID, 100 + f);
            say(EV_ABS, ABS_MT_POSITION_X, x);
            say(EV_ABS, ABS_MT_POSITION_Y, y);
            if (!f) {
                say(EV_ABS, ABS_X, x);
                say(EV_ABS, ABS_Y, y);
            }
        }
        if (!step) {
            say(EV_KEY, BTN_TOUCH, 1);
            say(EV_KEY, tool[fingers - 1], 1);
        }
        say(EV_SYN, SYN_REPORT, 0);
        usleep(12000);
    }
    for (int f = 0; f < fingers; f++) {
        say(EV_ABS, ABS_MT_SLOT, f);
        say(EV_ABS, ABS_MT_TRACKING_ID, -1);
    }
    say(EV_KEY, BTN_TOUCH, 0);
    say(EV_KEY, tool[fingers - 1], 0);
    say(EV_SYN, SYN_REPORT, 0);
    sleep(1);
    ioctl(pad, UI_DEV_DESTROY);
    return 0;
}
