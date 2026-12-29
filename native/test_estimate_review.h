static const char *const review_rows =
    "[{\"id\":\"r1\",\"importFile\":\"bid\",\"description\":\"Test stud #2 SPF\",\"size\":\"2x4\",\"unit\":\"lf\",\"qty\":100,"
    "\"category\":\"Framing\"},"
    "{\"id\":\"r2\",\"importFile\":\"bid\",\"description\":\"Test ridge vent\",\"unit\":\"lf\",\"qty\":10,\"category\":\"Roofing\"},"
    "{\"id\":\"r3\",\"importFile\":\"bid\",\"description\":\"Test owner lamp\",\"unit\":\"ea\",\"qty\":2,\"category\":\"Electrical\"},"
    "{\"id\":\"r4\",\"importFile\":\"bid\",\"description\":\"Test priced thing\",\"unit\":\"ea\",\"qty\":2,\"unitCost\":5,"
    "\"category\":\"Roofing\"}]";

static void review_search(HWND h, const wchar_t *text, const wchar_t *match) {
    HWND list = GetDlgItem(h, 14);
    wchar_t cell[512];
    CHECK(SetDlgItemTextW(h, 12, text));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(12, EN_CHANGE), (LPARAM)GetDlgItem(h, 12));
    CHECK(ListView_GetItemCount(list) == 1);
    ListView_GetItemText(list, 0, 6, cell, COUNT(cell));
    if (wcscmp(cell, match)) {
        fwprintf(stderr, L"FAILED match for %ls is '%ls'\n", text, cell);
        exit(1);
    }
}
static int type_review_price(HWND h) {
    inspector_change(h, 0, L"9");
    inspector_change(h, 1, L"yd");
    return IDOK;
}
static int review_cancel(HWND h) {
    HWND list = GetDlgItem(h, 14);
    CHECK(ListView_GetItemCount(list) > 0);
    review_search(h, L"test stud", L"Exact");
    CHECK(ListView_GetCheckState(list, 0) && IsWindowEnabled(GetDlgItem(h, IDOK)));
    ListView_SetCheckState(list, 0, FALSE);
    CHECK(!ListView_GetCheckState(list, 0) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static bool review_declined;
static int review_apply(HWND h) {
    HWND list = GetDlgItem(h, 14);
    wchar_t text[1024];
    combo_select(h, 10, (int)SendDlgItemMessageW(h, 10, CB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)L"Imported list: bid"));
    combo_select(h, 11, 1);
    CHECK(ListView_GetItemCount(list) == 4);
    // Nothing to apply: the tick does not stay.
    review_search(h, L"owner lamp", L"None");
    ListView_SetCheckState(list, 0, TRUE);
    CHECK(!ListView_GetCheckState(list, 0));
    dialog_press(h, 18);
    review_search(h, L"owner lamp", L"By others");
    CHECK(ListView_GetCheckState(list, 0));
    // $9 per yard is $3 per foot.
    review_search(h, L"ridge vent", L"Unit differs");
    expect_inspector(L"Edit Estimate Line", type_review_price);
    dialog_press(h, 17);
    review_search(h, L"ridge vent", L"Typed");
    ListView_GetItemText(list, 0, 7, text, COUNT(text));
    CHECK(!wcscmp(text, L"$3.00"));
    review_search(h, L"test stud", L"Exact");
    CHECK(ListView_GetCheckState(list, 0));
    expect_choice(L"Choose Price", L"$0.80 per lf");
    dialog_press(h, 16);
    GetDlgItemTextW(h, 15, text, COUNT(text));
    CHECK(wcsstr(text, L"Master List") && wcsstr(text, L"Converted to $0.80 per lf"));
    GetDlgItemTextW(h, 23, text, COUNT(text));
    CHECK(wcsstr(text, L"3 ticked. Priced: 1 of 4 now, 3 after. Still missing: 0."));
    CHECK(wcsstr(text, L"Total $10.00 now, $120.00 after."));
    CHECK(CheckDlgButton(h, 21, BST_CHECKED) && CheckDlgButton(h, 22, BST_CHECKED));
    dialog_press(h, 21);
    dialog_press(h, 22);
    if (review_declined)
        expect_step((DialogStep){335, L"Complete Estimate", NULL, NULL});
    dialog_press(h, IDOK);
    return IDOK;
}
static int review_file(HWND h) {
    review_search(h, L"owner lamp", L"None");
    dialog_press(h, 19);
    review_search(h, L"owner lamp", L"Exact");
    return IDCANCEL;
}
static void estimate_review_commands(const wchar_t *dir) {
    const int complete = command_id("estimating.complete");
    CHECK(complete > 0);
    Json *kept = copy(get(app.prefs, "estimatingMasterList"));
    const char *book = "{\"desc:test stud #2 spf 2x4\":{\"unit\":\"yd\",\"unitCost\":2.4,\"supplier\":\"Mill\"},"
                       "\"desc:test ridge vent\":{\"unit\":\"ea\",\"unitCost\":7}}";
    put(app.prefs, "estimatingMasterList", parse(book, strlen(book)));
    command(NEW_PLAN);
    put(plan(), "materialsListRows", parse(review_rows, strlen(review_rows)));
    changed(true);
    // Start from the plan as the history stores it.
    command(UNDO);
    command(REDO);
    CHECK(count(get(plan(), "materialsListRows")) == 4);
    uint64_t stamp = json_stamp(0, plan());
    // Cancel changes nothing, in the dialog or at the question after it.
    expect_step((DialogStep){335, L"Complete Estimate", NULL, review_cancel});
    command(complete);
    CHECK(json_stamp(0, plan()) == stamp);
    review_declined = true;
    expect_step((DialogStep){335, L"Complete Estimate", NULL, review_apply});
    expect_prompt(L"Complete Estimate", L"Total $10.00 now, $120.00 after.", IDNO);
    command(complete);
    review_declined = false;
    CHECK(json_stamp(0, plan()) == stamp);
    expect_step((DialogStep){335, L"Complete Estimate", NULL, review_apply});
    expect_prompt(L"Complete Estimate", L"Apply to this plan: 2 prices, 1 line marked by others", IDYES);
    command(complete);
    Json *rows = get(plan(), "materialsListRows");
    CHECK(fabs(num(at(rows, 0), "unitCost") - .8) < 1e-9 && is(at(rows, 0), "supplier", "Mill"));
    CHECK(num(at(rows, 1), "unitCost") == 3 && num(at(rows, 3), "unitCost") == 5);
    CHECK(flag(at(rows, 2), "notPriced") && !get(at(rows, 2), "unitCost"));
    // The shared vent price is per piece, so the price per foot stays out.
    CHECK(num(get(get(app.prefs, "estimatingMasterList"), "desc:test ridge vent"), "unitCost") == 7);
    Json *report = estimate(plan(), NULL);
    CHECK(num(report, "missing") == 0 && fabs(num(report, "subtotal") - 120) < 1e-9);
    drop(report);
    uint64_t done = json_stamp(0, plan());
    command(UNDO);
    CHECK(json_stamp(0, plan()) == stamp);
    command(REDO);
    CHECK(json_stamp(0, plan()) == done);
    wchar_t house[1024], file[1024];
    swprintf(house, COUNT(house), L"%ls\\review.house", dir);
    swprintf(file, COUNT(file), L"%ls\\quote.csv", dir);
    expect_file(true, L"house", house);
    command(SAVE_AS);
    Json *stored = read_plan(house);
    CHECK(json_stamp(0, get(stored, "materialsListRows")) == json_stamp(0, get(plan(), "materialsListRows")));
    drop(stored);
    command(UNDO);
    CHECK(save_bytes(file, "Code,Description,Unit,Price\nL-1,Test owner lamp,ea,$80.00\n"));
    expect_step((DialogStep){335, L"Complete Estimate", NULL, review_file});
    expect_file(false, L"csv", file);
    command(complete);
    CHECK(json_stamp(0, plan()) == stamp);
    CHECK(DeleteFileW(house) && DeleteFileW(file));
    if (kept)
        put(app.prefs, "estimatingMasterList", kept);
    else
        unset(app.prefs, "estimatingMasterList");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
