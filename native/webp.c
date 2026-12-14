#include "desktop.h"

// A bounded VP8L writer for opaque, top-down BGRX frames. The predictor
// uses the left pixel, or the one above at the start of each row. The
// subtract-green transform then decorrelates the remaining color channels.
typedef struct {
    FILE *file;
    unsigned pending;
    int n;
    bool failed;
    BYTE buffer[4096];
    size_t used;
} Bits;

static void flush_bits(Bits *b) {
    if (!b->failed && b->used && fwrite(b->buffer, 1, b->used, b->file) != b->used)
        b->failed = true;
    b->used = 0;
}
static void bits(Bits *b, unsigned value, int n) {
    b->pending |= value << b->n;
    b->n += n;
    while (b->n >= 8) {
        size_t pos = b->used;
        if (pos >= sizeof b->buffer) {
            flush_bits(b);
            pos = 0;
        }
        b->buffer[pos] = (BYTE)b->pending;
        b->used = pos + 1;
        b->pending >>= 8;
        b->n -= 8;
    }
}
static unsigned reverse_bits(unsigned x, int n) {
    unsigned v0 = 0;
    for (int i = 0; i < n; i++, x >>= 1)
        v0 = (v0 << 1) | (x & 1);
    return v0;
}
static void one_symbol(Bits *b, unsigned symbol) {
    bits(b, 5, 3);
    bits(b, symbol, 8);
}

enum { SYMBOLS = 280 };
typedef struct {
    unsigned freq[SYMBOLS], code[SYMBOLS];
    int length[SYMBOLS];
} Tree;

// Form complete canonical prefix codes. Raising the minimum leaf weight
// only when necessary keeps all code lengths within the 15 bit limit.
static void build_codes(Tree *t, int n) {
    for (unsigned least = 1;; least *= 2) {
        unsigned weight[2 * SYMBOLS] = {0};
        int parent[2 * SYMBOLS] = {0};
        for (int i = 0; i < n; i++)
            if (t->freq[i])
                weight[i] = t->freq[i] < least ? least : t->freq[i];
        int end = n;
        for (;;) {
            int a = -1, b = -1;
            for (int i = 0; i < end; i++) {
                if (!weight[i])
                    continue;
                if (a < 0 || weight[i] < weight[a]) {
                    b = a;
                    a = i;
                } else if (b < 0 || weight[i] < weight[b])
                    b = i;
            }
            if (b < 0)
                break;
            weight[end] = weight[a] + weight[b];
            weight[a] = weight[b] = 0;
            parent[a] = parent[b] = end++;
        }
        int longest = 0;
        for (int i = 0; i < n; i++) {
            if (!t->freq[i])
                continue;
            int depth = 0;
            for (int j = i; parent[j] > j; j = parent[j])
                depth++;
            t->length[i] = depth;
            if (depth > longest)
                longest = depth;
        }
        if (longest <= 15)
            break;
    }
    unsigned k = 0;
    for (int len = 1; len <= 15; len++, k <<= 1)
        for (int i = 0; i < n; i++)
            if (t->length[i] == len)
                t->code[i] = reverse_bits(k++, len);
}

static void write_codes(Bits *b, Tree *t, int n) {
    int only = 0, used = 0;
    for (int i = 0; i < n; i++)
        if (t->freq[i]) {
            only = i;
            used++;
        }
    // At least the first pixel is a literal, so a lone symbol fits a byte.
    if (used <= 1) {
        one_symbol(b, (unsigned)only);
        return;
    }
    build_codes(t, n);
    bits(b, 0, 1);
    bits(b, 15, 4);
    // Fixed four-bit codes for lengths 0 through 15. Omit repeat symbols.
    for (int i = 0; i < 19; i++)
        bits(b, i < 2 || i == 8 ? 0 : 4, 3);
    bits(b, 0, 1);
    for (int i = 0; i < n; i++)
        bits(b, reverse_bits(t->length[i], 4), 4);
}

static void symbol(Bits *b, Tree *t, unsigned k) {
    if (!b)
        t->freq[k]++;
    else if (!t->freq[k])
        b->failed = true;
    else
        bits(b, t->code[k], t->length[k]);
}
static int match_run(const uint32_t *p, int pos, int n, int offset) {
    if (pos < offset || p[pos] != p[pos - offset])
        return 0;
    int last = n - pos < 4096 ? n - pos : 4096;
    int i = 1;
    while (i < last && p[pos + i] == p[pos + i - offset])
        i++;
    return i;
}
static void encode_runs(Bits *b, Tree trees[3], const uint32_t *p, int w, int n) {
    for (int i = 0; i < n;) {
        int left = match_run(p, i, n, 1), above = match_run(p, i, n, w);
        int count0 = left > above ? left : above;
        if (count0 >= 4) {
            unsigned value = (unsigned)(count0 - 1);
            int extra = 0;
            while ((value >> extra) > 3)
                extra++;
            unsigned code = 2 * extra + (value >> extra);
            symbol(b, trees, 256 + code);
            if (b) {
                bits(b, value & ((1u << extra) - 1), extra);
                bits(b, left > above, 1);
            }
            i += count0;
        } else {
            uint32_t pixel = p[i++];
            symbol(b, trees, (pixel >> 8) & 255);
            symbol(b, trees + 1, (pixel >> 16) & 255);
            symbol(b, trees + 2, pixel & 255);
        }
    }
}
static void residuals(uint32_t *p, const BYTE *data, int w, int n, int quality, const BYTE *above) {
    // Keep the original channels at maximum quality. Lower settings round
    // near-identical colors together before lossless coding.
    int delta = 100 - quality, step = 1 + (delta * delta + delta * 20 + 150) / 300;
    int lut[256];
    for (int i = 0; i < 256; i++) {
        int v0 = (i + step / 2) / step * step;
        lut[i] = v0 > 255 || i == 255 ? 255 : v0;
    }
    for (int i = 0; i < n; i++) {
        int prior = i % w ? i - 1 : i - w;
        const BYTE *src = data + i * 4, *pred = prior >= 0 ? data + prior * 4 : above;
        int g = lut[src[1]] - (pred ? lut[pred[1]] : 0);
        int r = lut[src[2]] - (pred ? lut[pred[2]] : 0) - g;
        int blue = lut[src[0]] - (pred ? lut[pred[0]] : 0) - g;
        p[i] = (uint32_t)((r & 255) << 16 | (g & 255) << 8 | (blue & 255));
    }
}
static bool webp_pass(Bits *b, Tree trees[3], PixelRows read_rows, void *source, int w, int h, int quality) {
    int lines = image_strip(w, h);
    uint32_t *p = malloc((size_t)w * lines * sizeof *p);
    if (!p)
        return false;
    BYTE last[4] = {0};
    bool ok = true;
    for (int row = 0; row < h; row += lines) {
        int rows = h - row < lines ? h - row : lines;
        const BYTE *pixels = read_rows(source, row, rows);
        if (!pixels) {
            ok = false;
            break;
        }
        residuals(p, pixels, w, w * rows, quality, row ? last : NULL);
        memcpy(last, pixels + (size_t)(rows - 1) * w * 4, 4);
        encode_runs(b, trees, p, w, w * rows);
        if (b && b->failed) {
            ok = false;
            break;
        }
    }
    free(p);
    return ok;
}
bool webp_rows(FILE *file, int w, int h, int quality, PixelRows read_rows, void *source) {
    if (!file || !read_rows || w <= 0 || w > 16384 || h <= 0 || h > 16384 || quality < 10 || quality > 100)
        return false;
    Bits stream = {.file = file}, *b = &stream;
    Tree trees[3] = {0};
    if (!webp_pass(NULL, trees, read_rows, source, w, h, quality))
        return false;
    if (fwrite("RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f", 1, 21, file) != 21)
        return false;
    bits(b, w - 1, 14);
    bits(b, h - 1, 14);
    bits(b, 0, 4);
    bits(b, 1, 3);
    bits(b, 7, 3);
    bits(b, 0, 1);
    one_symbol(b, 1);
    one_symbol(b, 0);
    one_symbol(b, 0);
    one_symbol(b, 255);
    one_symbol(b, 0);
    bits(b, 5, 3);
    bits(b, 0, 3);
    write_codes(b, trees, SYMBOLS);
    write_codes(b, trees + 1, 256);
    write_codes(b, trees + 2, 256);
    one_symbol(b, 0);
    // Two one-bit distance symbols, the previous row and previous pixel.
    bits(b, 3, 3);
    bits(b, 0, 1);
    bits(b, 1, 8);
    if (!webp_pass(b, trees, read_rows, source, w, h, quality))
        return false;
    if (b->n)
        bits(b, 0, 8 - b->n);
    flush_bits(b);
    long end = ftell(file);
    if (end < 25 || b->failed)
        return false;
    uint32_t payload = (uint32_t)end - 20, size = payload + (payload & 1) + 12;
    if ((payload & 1) && fputc(0, file) == EOF)
        return false;
    return fseek(file, 4, SEEK_SET) == 0 && fwrite(&size, 4, 1, file) == 1 && fseek(file, 16, SEEK_SET) == 0 &&
           fwrite(&payload, 4, 1, file) == 1 && fseek(file, 0, SEEK_END) == 0 && !ferror(file);
}

typedef struct {
    const BYTE *pixels;
    int w;
} MemoryImage;
static const BYTE *memory_rows(void *context, int y, int lines) {
    (void)lines;
    MemoryImage *img = context;
    return img->pixels + (size_t)y * img->w * 4;
}
bool write_webp(FILE *file, const BYTE *pixels, int w, int h, int quality) {
    MemoryImage img = {pixels, w};
    return pixels && webp_rows(file, w, h, quality, memory_rows, &img);
}
