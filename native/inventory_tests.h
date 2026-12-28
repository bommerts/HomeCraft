#pragma once
/* The public X18 inventory. The build gives every asset row the ID
   x18-{uuid}, while the other rows run as commands from the picker. */
enum { X18_ENTRIES = 6792 };
enum { X18_UUID, X18_KIND, X18_NAME, X18_FOLDER, X18_FIELDS };
typedef struct {
    char *field[X18_FIELDS];
} X18Row;
/* Independently check the public names without changing any asset key. */
static void x18_display(char *label) {
    const char *brands[] = {"Rabbitt Design", "Rabbitts", "RABBITTS", "Rabs", "RABS"};
    for (int i = 0; i < COUNT(brands); i++) {
        size_t length = strlen(brands[i]);
        char *at;
        while ((at = strstr(label, brands[i])) != NULL) {
            char *end = at + length;
            if (*end == ' ' || *end == '-')
                end++;
            else if (!*end && at > label && (at[-1] == ' ' || at[-1] == '-'))
                at--;
            memmove(at, end, strlen(end) + 1);
        }
    }
}
static X18Row *x18_rows(void) {
    static X18Row rows[X18_ENTRIES];
    static char *source;
    if (source)
        return rows;
    // The suites run in target/release. Also accept the project folder.
    FILE *f = _wfopen(L"../../native/x18.tsv", L"rb");
    if (!f)
        f = _wfopen(L"native/x18.tsv", L"rb");
    CHECK(f && !fseek(f, 0, SEEK_END));
    long size = ftell(f);
    CHECK(size > 0 && size < 4 * 1024 * 1024 && !fseek(f, 0, SEEK_SET));
    source = resize(NULL, (size_t)size + 1);
    CHECK(fread(source, 1, (size_t)size, f) == (size_t)size && !fclose(f));
    source[size] = 0;
    int n = 0;
    for (char *line = source; *line; n++) {
        char *end = strchr(line, '\n');
        CHECK(n < X18_ENTRIES && end);
        char *next = end + 1;
        if (end > line && end[-1] == '\r')
            end--;
        *end = 0;
        for (int k = 0; k < X18_FIELDS; k++) {
            rows[n].field[k] = line;
            char *tab = strchr(line, '\t');
            CHECK(tab || k == X18_FIELDS - 1);
            if (tab) {
                *tab = 0;
                line = tab + 1;
            }
        }
        CHECK(strlen(rows[n].field[X18_UUID]) == 36 && *rows[n].field[X18_NAME] && *rows[n].field[X18_FOLDER]);
        x18_display(rows[n].field[X18_NAME]);
        x18_display(rows[n].field[X18_FOLDER]);
        line = next;
    }
    CHECK(n == X18_ENTRIES);
    return rows;
}
