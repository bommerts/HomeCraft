#include "house.h"
#include <ctype.h>
#include <limits.h>
#include <stdarg.h>

enum { VALUE_LIMIT = 1000000, DEPTH_LIMIT = 96, MEMBER_LIMIT = 16384 };

void *resize(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q)
        abort();
    return q;
}
static char *duplicate(const char *s) {
    size_t n = strlen(s) + 1;
    return memcpy(resize(NULL, n), s, n);
}
Json *node(Kind k) {
    Json *j = resize(NULL, sizeof *j);
    memset(j, 0, sizeof *j);
    j->kind = k;
    return j;
}
void drop(Json *j) {
    if (!j)
        return;
    EACH (j, i)
        drop(at(j, i));
    free(j->child);
    free(j->value);
    free(j->key);
    free(j);
}
Json *push(Json *a, Json *c) {
    if (!a || !c || (a->kind != ARRAY && (a->kind != OBJECT || !c->key))) {
        drop(c);
        return NULL;
    }
    if (a->n < 0 || a->n > a->cap || a->n > INT_MAX / 2) {
        drop(c);
        return NULL;
    }
    if (a->n == a->cap) {
        a->cap = a->cap ? 2 * a->cap : 4;
        a->child = resize(a->child, sizeof *a->child * (size_t)a->cap);
    }
    a->child[a->n++] = c;
    return c;
}
Json *copy(const Json *j) {
    if (!j)
        return NULL;
    Json *c = node(j->kind);
    c->number = j->number;
    if (j->value)
        c->value = duplicate(j->value);
    if (j->key)
        c->key = duplicate(j->key);
    EACH (j, i)
        push(c, copy(at(j, i)));
    return c;
}
Json *get(const Json *j, const char *key) {
    if (j && j->kind == OBJECT)
        EACH (j, i) {
            Json *c = at(j, i);
            if (c->key && SAME(key, c->key))
                return c;
        }
    return NULL;
}
Json *find_id(const Json *a, const char *s) {
    EACH (a, i)
        if (is(at(a, i), "id", s))
            return at(a, i);
    return NULL;
}
Json *put(Json *j, const char *key, Json *c) {
    if (!j || j->kind != OBJECT || !key || !c) {
        drop(c);
        return NULL;
    }
    char *k = duplicate(key);
    free(c->key);
    c->key = k;
    EACH (j, i)
        if (SAME(at(j, i)->key, k)) {
            if (at(j, i) != c)
                drop(at(j, i));
            j->child[i] = c;
            return c;
        }
    return push(j, c);
}
void remove_at(Json *a, int i) {
    if (at(a, i)) {
        drop(at(a, i));
        --a->n;
        memmove(a->child + i, a->child + i + 1, (size_t)(a->n - i) * sizeof *a->child);
    }
}
void unset(Json *o, const char *key) {
    if (!o || o->kind != OBJECT)
        return;
    EACH (o, i)
        if (SAME(at(o, i)->key, key)) {
            remove_at(o, i);
            return;
        }
}
Json *ensure(Json *o, const char *key, Kind kind) {
    Json *child = get(o, key);
    if (!child || child->kind == NIL)
        return put(o, key, node(kind));
    return child->kind == kind ? child : NULL;
}
static Json *parent_at(Json *p, const char **path, bool add_missing) {
    const char *dot0;
    while (p && (dot0 = strchr(*path, '.')) != NULL) {
        char key[128];
        size_t n = (size_t)(dot0 - *path);
        if (n == 0 || n >= sizeof key)
            return NULL;
        memcpy(key, *path, n);
        key[n] = 0;
        *path = dot0 + 1;
        p = add_missing ? ensure(p, key, OBJECT) : get(p, key);
    }
    return p;
}
Json *property(Json *root, const char *path) {
    Json *parent = parent_at(root, &path, false);
    return get(parent, path);
}
bool assign_property(Json *root, const char *path, Json *value) {
    Json *parent = parent_at(root, &path, true);
    if (!value) {
        unset(parent, path);
        return parent != NULL;
    }
    return put(parent, path, value) != NULL;
}
void merge_fields(Json *dst, const Json *src) {
    if (!dst || !src || dst == src || dst->kind != OBJECT || src->kind != OBJECT)
        return;
    EACH (src, i) {
        Json *item = at(src, i), *old = get(dst, item->key);
        if (old && old->kind == OBJECT && item->kind == OBJECT)
            merge_fields(old, item);
        else
            put(dst, item->key, copy(item));
    }
}
Json *string_value(const char *s) {
    Json *c = node(STRING);
    c->value = duplicate(s);
    return c;
}
const char *trim_field(Json *j, const char *key) {
    Json *item = get(j, key);
    if (!item || item->kind != STRING || !item->value)
        return "";
    char *s = item->value;
    size_t skip = strspn(s, " \t\r\n"), n = strlen(s + skip);
    while (n && strchr(" \t\r\n", s[skip + n - 1]))
        n--;
    if (skip)
        memmove(s, s + skip, n);
    s[n] = 0;
    return s;
}
void setstr(Json *j, const char *key, const char *s) {
    put(j, key, string_value(s));
}
void setnum(Json *j, const char *key, double x) {
    Json *c = node(NUMBER);
    c->number = x;
    put(j, key, c);
}
// Parsed numbers retain their exact source spelling, including precision
// beyond a double. An in-place edit must invalidate that spelling before
// the next undo snapshot, save or export.
void update_number(Json *value, double x) {
    if (value && value->kind == NUMBER && x != value->number) {
        free(value->value);
        value->value = NULL;
        value->number = x;
    }
}
void push_number(Json *array, double x) {
    if (array && array->kind == ARRAY) {
        Json *value = node(NUMBER);
        value->number = x;
        push(array, value);
    }
}
void setbool(Json *j, const char *key, bool b) {
    Json *c = node(J_BOOL);
    c->number = b;
    put(j, key, c);
}
double number(const Json *j, const char *key, double fallback) {
    Json *c = get(j, key);
    return c && c->kind == NUMBER ? c->number : fallback;
}
typedef struct {
    char *s;
    size_t n, cap;
    bool failed;
    int values;
} Buffer;
static void append(Buffer *b, const char *s, size_t n) {
    if (b->failed || b->n > LIMIT || n > LIMIT - b->n) {
        b->failed = true;
        return;
    }
    size_t need = b->n + n + 1;
    if (need > b->cap) {
        b->cap = need + need / 2 + 16;
        b->s = resize(b->s, b->cap);
    }
    memcpy(b->s + b->n, s, n);
    b->n += n;
    b->s[b->n] = 0;
}
static void one(Buffer *b, char c) {
    append(b, &c, 1);
}
/* end can be NULL for a NUL-terminated string. Invalid or incomplete
   sequences return zero without reading past the terminator. */
static size_t char_bytes(const char *s, const char *end) {
    unsigned c = (unsigned char)*s;
    if (c < 128)
        return 1;
    if (c < 194 || c > 244)
        return 0;
    size_t n = c < 224 ? 2 : c < 240 ? 3 : 4;
    if (end && (size_t)(end - s) < n)
        return 0;
    unsigned first = (unsigned char)s[1];
    if ((c == 224 && first < 160) || (c == 237 && first >= 160) || (c == 240 && first < 144) ||
        (c == 244 && first >= 144))
        return 0;
    for (size_t k = 1; k < n; k++)
        if (((unsigned char)s[k] & 192) != 128)
            return 0;
    return n;
}
/* printf precision measures bytes. Remove a partial character at either a
   precision boundary or the end of a fixed buffer, keeping the suffix. */
void format_utf8(char *dst, size_t cap, const char *fmt, ...) {
    if (!dst || !cap)
        return;
    va_list args;
    va_start(args, fmt);
    int n = vsnprintf(dst, cap, fmt, args);
    va_end(args);
    if (n < 0) {
        dst[0] = 0;
        return;
    }
    char *source = dst, *target = dst;
    while (*source) {
        size_t size = char_bytes(source, NULL);
        if (!size) {
            source++;
            continue;
        }
        if (target != source)
            memmove(target, source, size);
        source += size;
        target += size;
    }
    *target = 0;
}
static void quote(Buffer *b, const char *s) {
    if (!s) {
        b->failed = true;
        return;
    }
    one(b, '"');
    while (*s) {
        const char *start = s;
        while ((unsigned char)*s >= 32 && *s != '"' && *s != '\\') {
            size_t n = (unsigned char)*s < 128 ? 1 : char_bytes(s, NULL);
            if (!n) {
                b->failed = true;
                return;
            }
            s += n;
        }
        append(b, start, (size_t)(s - start));
        if (!*s)
            break;
        if ((unsigned char)*s < 32) {
            char tmp[8];
            snprintf(tmp, sizeof tmp, "\\u%04x", (unsigned char)*s);
            append(b, tmp, 6);
        } else {
            one(b, '\\');
            one(b, *s);
        }
        s++;
    }
    one(b, '"');
}
/* The original materials list format has one non-text value in a
   string field. Only decode that entire value, never truncate a string
   at an embedded NUL or accept such a character in an object key. */
static const char no_supplier[] = "\"\\u0000none\"";
static void emit(Buffer *b, const Json *j, size_t *offsets, int depth) {
    if (!j || b->failed || depth > DEPTH_LIMIT || ++b->values > VALUE_LIMIT ||
        (j->kind == OBJECT && j->n > MEMBER_LIMIT)) {
        b->failed = true;
        return;
    }
    char tmp[48];
    const char *s;
    switch (j->kind) {
    case OBJECT:
    case ARRAY:
        one(b, j->kind == OBJECT ? '{' : '[');
        EACH (j, i) {
            Json *c = at(j, i);
            if (i)
                one(b, ',');
            if (offsets)
                offsets[i] = b->n;
            if (j->kind == OBJECT) {
                quote(b, c->key);
                one(b, ':');
            }
            emit(b, c, NULL, depth + 1);
            if (b->failed)
                return;
        }
        one(b, j->kind == OBJECT ? '}' : ']');
        if (offsets)
            offsets[count(j)] = b->n;
        return;
    case STRING:
        if (j->key && SAME(j->key, "supplier") && SAME(j->value, "#none"))
            append(b, no_supplier, sizeof no_supplier - 1);
        else
            quote(b, j->value);
        return;
    case NUMBER:
        if (!isfinite(j->number)) {
            b->failed = true;
            return;
        }
        /* A coordinate that returns to zero should not create an undo step
           just because a transform produced negative zero. */
        if (j->value)
            s = j->value;
        else if (j->number == 0)
            s = "0";
        else {
            snprintf(tmp, sizeof tmp, "%.17g", j->number);
            s = tmp;
        }
        break;
    case J_BOOL:
        s = j->number ? "true" : "false";
        break;
    default:
        s = "null";
    }
    append(b, s, strlen(s));
}
char *encode(const Json *j) {
    return encode_fields(j, NULL);
}
char *encode_fields(const Json *j, size_t *offsets) {
    Buffer b = {0};
    emit(&b, j, offsets, 0);
    if (b.failed) {
        free(b.s);
        return NULL;
    }
    return b.s;
}

typedef struct {
    const char *s, *end;
    int remaining;
} Reader;
static char peek(Reader *r) {
    return r->s < r->end ? *r->s : 0;
}
static bool take(Reader *r, char c) {
    if (peek(r) != c)
        return false;
    r->s++;
    return true;
}
static void space(Reader *r) {
    while (peek(r) && strchr(" \r\n\t", peek(r)))
        r->s++;
}
static int hex4(Reader *r) {
    int a = 0;
    for (int i = 0; i < 4; i++) {
        int c = tolower((unsigned char)peek(r));
        if (!isxdigit(c))
            return -1;
        a = a * 16 + (isdigit(c) ? c - '0' : c - 'a' + 10);
        r->s++;
    }
    return a;
}
static void utf8(Buffer *b, int c) {
    if (c < 128) {
        one(b, (char)c);
        return;
    }
    if (c >= 65536) {
        one(b, (char)(240 | (c >> 18)));
        one(b, (char)(128 | ((c >> 12) & 63)));
    } else if (c >= 2048)
        one(b, (char)(224 | (c >> 12)));
    else
        one(b, (char)(192 | (c >> 6)));
    if (c >= 2048)
        one(b, (char)(128 | ((c >> 6) & 63)));
    one(b, (char)(128 | (c & 63)));
}
static char *read_string(Reader *r) {
    if (!take(r, '"'))
        return NULL;
    Buffer b = {0};
    while (r->s < r->end) {
        const char *start = r->s;
        while (r->s < r->end && (unsigned char)*r->s >= 32 && *r->s != '"' && *r->s != '\\') {
            size_t n = (unsigned char)*r->s < 128 ? 1 : char_bytes(r->s, r->end);
            if (!n)
                goto bad;
            r->s += n;
        }
        if (r->s == r->end)
            break;
        if (r->s != start)
            append(&b, start, (size_t)(r->s - start));
        unsigned char c = (unsigned char)*r->s++;
        if (c == '"') {
            if (!b.failed)
                return b.s ? b.s : duplicate("");
            break;
        }
        if (c < 32)
            break;
        if (c == '\\') {
            if (take(r, 'u')) {
                int u = hex4(r);
                if (u >= 0xd800 && u < 0xdc00) {
                    if (!take(r, '\\') || !take(r, 'u'))
                        break;
                    int lo = hex4(r);
                    if (lo < 0xdc00 || lo >= 0xe000)
                        break;
                    u = 65536 + 1024 * (u - 0xd800) + lo - 0xdc00;
                }
                if (u <= 0 || (u >= 0xdc00 && u < 0xe000))
                    break;
                utf8(&b, u);
            } else {
                const char *esc = "\"\\/bfnrt", *q = strchr(esc, peek(r));
                if (!q || !*q)
                    break;
                one(&b, "\"\\/\b\f\n\r\t"[q - esc]);
                r->s++;
            }
        }
    }
bad:
    free(b.s);
    return NULL;
}

static bool digits(Reader *r) {
    const char *start = r->s;
    while (isdigit((unsigned char)peek(r)))
        r->s++;
    return r->s != start;
}
/* Small objects are checked as their keys arrive. For large objects sort
   just the key pointers so the stored order and history offsets stay intact. */
enum { SMALL_OBJECT = 24 };
static int compare_keys(const void *a, const void *b) {
    return strcmp(*(const char *const *)a, *(const char *const *)b);
}
static bool unique_keys(const Json *j) {
    if (j->n <= SMALL_OBJECT)
        return true;
    const char **names = resize(NULL, (size_t)j->n * sizeof *names);
    EACH (j, i)
        names[i] = at(j, i)->key;
    qsort(names, (size_t)j->n, sizeof *names, compare_keys);
    bool ok = true;
    for (int i = 1; i < j->n; i++)
        if (SAME(names[i - 1], names[i])) {
            ok = false;
            break;
        }
    free(names);
    return ok;
}
static Json *read_value(Reader *r, int depth) {
    if (depth > DEPTH_LIMIT || --r->remaining < 0)
        return NULL;
    space(r);
    char ch = peek(r);
    if (ch == '{' || ch == '[') {
        bool obj = ch == '{';
        r->s++;
        Json *j = node(obj ? OBJECT : ARRAY);
        char end = obj ? '}' : ']';
        space(r);
        if (take(r, end))
            return j;
        do {
            char *key = NULL;
            space(r);
            if (obj) {
                key = read_string(r);
                space(r);
                if (!key || !take(r, ':') || j->n >= MEMBER_LIMIT || (j->n < SMALL_OBJECT && get(j, key))) {
                    free(key);
                    break;
                }
            }
            Json *c;
            space(r);
            if (key && SAME(key, "supplier") && (size_t)(r->end - r->s) >= sizeof no_supplier - 1 &&
                !memcmp(r->s, no_supplier, sizeof no_supplier - 1)) {
                r->s += sizeof no_supplier - 1;
                c = string_value("#none");
                if (depth + 1 > DEPTH_LIMIT || --r->remaining < 0) {
                    drop(c);
                    c = NULL;
                }
            } else
                c = read_value(r, depth + 1);
            if (!c) {
                free(key);
                break;
            }
            c->key = key;
            push(j, c);
            space(r);
            if (take(r, end)) {
                if (!obj || unique_keys(j))
                    return j;
                break;
            }
        } while (take(r, ','));
        drop(j);
        return NULL;
    }
    if (ch == '"') {
        char *s = read_string(r);
        if (!s)
            return NULL;
        Json *j = node(STRING);
        j->value = s;
        return j;
    }
    if (ch == '-' || isdigit((unsigned char)ch)) {
        const char *start = r->s;
        take(r, '-');
        if (!take(r, '0') && !digits(r))
            return NULL;
        if (take(r, '.') && !digits(r))
            return NULL;
        if (take(r, 'e') || take(r, 'E')) {
            if (!take(r, '+'))
                take(r, '-');
            if (!digits(r))
                return NULL;
        }
        size_t n = (size_t)(r->s - start);
        if (n > 128)
            return NULL;
        Json *j = node(NUMBER);
        j->value = resize(NULL, n + 1);
        memcpy(j->value, start, n);
        j->value[n] = 0;
        j->number = strtod(j->value, NULL);
        if (!isfinite(j->number)) {
            drop(j);
            return NULL;
        }
        return j;
    }
    const char *word = ch == 't' ? "true" : ch == 'f' ? "false" : "null";
    size_t n = strlen(word);
    if ((size_t)(r->end - r->s) < n || memcmp(r->s, word, n))
        return NULL;
    r->s += n;
    Json *j = node(ch == 'n' ? NIL : J_BOOL);
    j->number = ch == 't';
    return j;
}
Json *parse(const char *s, size_t len) {
    if (!s || len > LIMIT)
        return NULL;
    Reader r = {s, s + len, VALUE_LIMIT};
    if (len >= 3 && !memcmp(s, "\xef\xbb\xbf", 3))
        r.s += 3;
    Json *j = read_value(&r, 0);
    space(&r);
    if (r.s != r.end) {
        drop(j);
        return NULL;
    }
    return j;
}

/* Hash the in-memory tree without allocating a second serialized plan. */
static uint64_t mix_bytes(uint64_t h, const void *p, size_t n) {
    const unsigned char *b = p;
    for (size_t i = 0; i < n; i++)
        h = (h ^ b[i]) * UINT64_C(1099511628211);
    return h;
}
uint64_t json_stamp(uint64_t seed, const Json *o) {
    uint64_t h = seed ? seed : UINT64_C(14695981039346656037);
    if (!o)
        return mix_bytes(h, "?", 1);
    if (o->key)
        h = mix_bytes(h, o->key, strlen(o->key) + 1);
    h = mix_bytes(h, &o->kind, sizeof o->kind);
    if (o->kind == NUMBER || o->kind == J_BOOL)
        h = mix_bytes(h, &o->number, sizeof(double));
    else if (o->kind == STRING)
        h = mix_bytes(h, str(o), strlen(str(o)) + 1);
    else {
        h = mix_bytes(h, &o->n, sizeof o->n);
        EACH (o, i)
            h = json_stamp(h, at(o, i));
    }
    return h;
}
