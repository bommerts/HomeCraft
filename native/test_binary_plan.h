/* Synthetic .plan records used in the parser and desktop round-trip tests.
   No drawing, user file or third-party application is required. */
#ifndef TEST_BINARY_PLAN_H
#define TEST_BINARY_PLAN_H
static void put32(BYTE *p, uint32_t value) {
    memcpy(p, &value, 4);
}
static void put64f(BYTE *p, double value) {
    memcpy(p, &value, 8);
}
static void binary_plan_record(BYTE *p, unsigned type, unsigned size) {
    put32(p, 0xabcd | (type << 16));
    put32(p + 4, size - 4);
}
static int binary_plan_wall(BYTE *p, V a, V b, bool door) {
    unsigned len = 105 + (door ? 50 : 0);
    binary_plan_record(p, 6, len);
    binary_plan_record(p + 8, 31, 97);
    V u = unit(sub(b, a));
    put64f(p + 58, a.x);
    put64f(p + 66, a.y);
    put64f(p + 74, u.x);
    put64f(p + 82, u.y);
    put64f(p + 90, dist(a, b));
    if (door) {
        BYTE *o = p + 105;
        binary_plan_record(o, 9, 50);
        put64f(o + 8, 150);
        put64f(o + 16, 36);
        put64f(o + 34, 84);
        put64f(o + 42, 84);
    }
    return (int)len;
}
static int binary_plan_label(BYTE *p, const char *s, V pos) {
    unsigned n = (unsigned)strlen(s);
    binary_plan_record(p, 25, 77 + n);
    put32(p + 42, (uint32_t)-55);
    put64f(p + 50, pos.x);
    put64f(p + 58, pos.y);
    put32(p + 72, n);
    memcpy(p + 76, s, n + 1);
    return (int)(77 + n);
}
static int binary_plan_text(BYTE *p, const char *s) {
    unsigned n = (unsigned)strlen(s);
    put32(p, n);
    memcpy(p + 4, s, n + 1);
    return (int)n + 5;
}
static int binary_plan_type_data(BYTE *p, unsigned ref, const char *name, const double *ends, int n) {
    put32(p, ref);
    int pos = 16 + binary_plan_text(p + 16, name);
    int len = pos + 55 + 40 * (n + 1);
    binary_plan_record(p + 8, 215, (unsigned)len - 8);
    put32(p + pos, (unsigned)n + 1);
    for (int i = 0; i < n; i++)
        put64f(p + pos + 4 + (i + 1) * 40, ends[i]);
    return len;
}
static int binary_plan_typed_wall(BYTE *p, V a, V b, unsigned ref) {
    int pos = binary_plan_wall(p, a, b, false);
    p[pos + 10] = 1;
    put32(p + pos + 11, ref);
    binary_plan_record(p + pos + 35, 93, 24);
    binary_plan_record(p, 6, (unsigned)pos + 59);
    return pos + 59;
}
static int binary_plan_box_data(BYTE *dst, const char *label, V p, double dir, double w, double d, double h,
                          double top, bool old, bool cabinet) {
    double values[] = {p.x, p.y, 0, dir, d, w, h, top};
    int n = 108;
    for (int k = 0; k < COUNT(values); k++) {
        if (old && k == 5) {
            put32(dst + n, (unsigned)round(values[k] * 16));
            n += 4;
        } else {
            put64f(dst + n, values[k]);
            n += 8;
        }
    }
    n += 16;
    n += binary_plan_text(dst + n, label);
    binary_plan_record(dst, cabinet ? 15 : 123, (unsigned)n);
    return n;
}
static int binary_plan_window_data(BYTE *p, V a, V b, unsigned ref, const char *label, bool door) {
    int n = binary_plan_typed_wall(p, a, b, ref);
    BYTE *o = p + n;
    put64f(o + 108, door ? 100 : 70);
    put64f(o + 116, door ? 36 : 48);
    put64f(o + 134, door ? 80 : 48);
    put64f(o + 142, door ? 80 : 84);
    int len = 166 + binary_plan_text(o + 166, label);
    binary_plan_record(o, door ? 9 : 10, (unsigned)len);
    binary_plan_record(p, 6, (unsigned)(n + len));
    return n + len;
}
static int binary_plan_room_bytes(BYTE data[8192]) {
    memset(data, 0, 8192);
    data[0] = 1;
    data[1] = 0xca;
    put32(data + 2, 3810);
    const double layers[] = {.5, .51, .9475, 6.4475, 6.9475}, inside[] = {.5, 4, 4.5};
    int n = 14;
    n += binary_plan_type_data(data + n, 37, "Siding-6", layers, COUNT(layers));
    n += binary_plan_type_data(data + n, 103, "Interior-4", inside, COUNT(inside));
    int floor0 = n;
    n += 24;
    n += binary_plan_window_data(data + n, v(0, 0), v(200, 0), 37, "Door E21", true);
    n += binary_plan_window_data(data + n, v(200, 0), v(200, 140), 37, "Double Hung", false);
    n += binary_plan_typed_wall(data + n, v(200, 140), v(0, 140), 37);
    n += binary_plan_typed_wall(data + n, v(0, 140), v(0, 0), 37);
    n += binary_plan_typed_wall(data + n, v(100, 0), v(100, 140), 103);
    n += binary_plan_box_data(data + n, "Base Cabinet", v(50, 136.5), -1, 30, 24, 36, 36, false, true);
    n += binary_plan_box_data(data + n, "Wall Cabinet", v(50, 136.5), -1, 30, 12, 36, 90, false, true);
    n += binary_plan_box_data(data + n, "Double Door Refrigerator", v(150, 3.5), 1, 36, 27, 70, 70, false, false);
    int room = n;
    n += 50;
    n += binary_plan_text(data + n, "Kitchen");
    put64f(data + n, 120);
    put64f(data + n + 8, 120);
    put64f(data + n + 16, 50);
    put64f(data + n + 24, 70);
    put64f(data + n + 112, 109.125);
    n += 120;
    binary_plan_record(data + room, 23, (unsigned)(n - room));
    int length0 = binary_plan_label(data + n, "Study", v(150, 70));
    put32(data + n + 42, 0);
    n += length0;
    binary_plan_record(data + floor0, 30, (unsigned)(n - floor0));
    return n;
}
#endif
