use super::*;

/// A small PDF writer for these tests. Object 1 is the catalog.
#[derive(Clone, Default)]
pub(crate) struct Maker(Vec<(u32, String)>);

impl Maker {
    pub(crate) fn add(&mut self, id: u32, body: impl Into<String>) {
        self.0.push((id, body.into()));
    }

    pub(crate) fn table(&self) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        append(&mut out, &self.0, None);
        out
    }

    /// Everything except streams goes into one compressed object stream,
    /// found through a compressed cross-reference stream with a predictor.
    fn packed(&self) -> Vec<u8> {
        let mut out = b"%PDF-1.6\n%\xe2\xe3\n".to_vec();
        let (mut head, mut body) = (String::new(), String::new());
        for (id, text) in &self.0 {
            head += &format!("{id} {} ", body.len());
            body += text;
            body.push(' ');
        }
        let first = head.len();
        let data = stored(format!("{head}{body}").as_bytes());
        let at = out.len();
        out.extend(
            format!(
                "90 0 obj\n<</Type/ObjStm/N {}/First {first}/Filter/FlateDecode/Length {}>>stream\r\n",
                self.0.len(),
                data.len()
            )
            .bytes(),
        );
        out.extend(data);
        out.extend(b"\nendstream\nendobj\n");
        let xref = out.len();
        let mut rows = vec![];
        let mut above = [0u8; 5];
        for id in 0..92u32 {
            let place = self.0.iter().position(|(n, _)| *n == id);
            let row = match (id, place) {
                (90, _) => [1, (at >> 8) as u8, at as u8, 0, 0],
                (91, _) => [1, (xref >> 8) as u8, xref as u8, 0, 0],
                (_, Some(i)) => [2, 0, 90, 0, i as u8],
                _ => [0; 5],
            };
            rows.push(2);
            for i in 0..5 {
                rows.push(row[i].wrapping_sub(above[i]));
            }
            above = row;
        }
        let data = stored(&rows);
        out.extend(
            format!(
                "91 0 obj\n<</Type/XRef/W[1 2 2]/Size 92/Root 1 0 R/Filter[/FlateDecode]/DecodeParms[<</Predictor 12/Columns 5>>]/Length {}>>\nstream\n",
                data.len()
            )
            .bytes(),
        );
        out.extend(data);
        out.extend(format!("\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n").bytes());
        out
    }
}

/// Write objects with their own table, as an editor does when it saves
/// changes at the end of an existing file.
fn append(out: &mut Vec<u8>, objects: &[(u32, String)], previous: Option<usize>) -> usize {
    let mut rows = String::new();
    for (id, body) in objects {
        rows += &format!("{id} 1\n{:010} 00000 n \n", out.len());
        out.extend(format!("{id} 0 obj\n{body}\nendobj\n").bytes());
    }
    let xref = out.len();
    let previous = previous.map_or(String::new(), |n| format!("/Prev {n}"));
    out.extend(
        format!(
            "xref\n0 1\n0000000000 65535 f \n{rows}trailer\n<</Size 200/Root 1 0 R{previous}>>\nstartxref\n{xref}\n%%EOF\n"
        )
        .bytes(),
    );
    xref
}

fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 1, 1];
    out.extend((data.len() as u16).to_le_bytes());
    out.extend((!(data.len() as u16)).to_le_bytes());
    out.extend(data);
    out.extend([0; 4]);
    out
}

pub(crate) fn one_page(page: &str, notes: &[&str]) -> Maker {
    let mut m = Maker::default();
    m.add(1, "<</Type/Catalog/Pages 2 0 R>>");
    m.add(
        2,
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 100]>>",
    );
    let refs: String = (0..notes.len()).map(|i| format!("{} 0 R ", 10 + i)).collect();
    m.add(3, format!("<</Type/Page/Parent 2 0 R{page}/Annots[{refs}]>>"));
    for (i, note) in notes.iter().enumerate() {
        m.add(10 + i as u32, format!("<</Type/Annot{note}>>"));
    }
    m
}

/// Pages of the given size with one line and one text markup each.
pub(crate) fn sample_pdf(pages: usize, size: [f64; 2], shift: f64, word: &str) -> Vec<u8> {
    let mut m = Maker::default();
    m.add(1, "<</Type/Catalog/Pages 2 0 R>>");
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 10 + i * 3)).collect();
    m.add(
        2,
        format!(
            "<</Type/Pages/Kids[{kids}]/MediaBox[0 0 {} {}]>>",
            size[0], size[1]
        ),
    );
    for i in 0..pages as u32 {
        let id = 10 + i * 3;
        m.add(
            id,
            format!("<</Type/Page/Annots[{} 0 R {} 0 R]>>", id + 1, id + 2),
        );
        m.add(id + 1, format!("<</Subtype/Line/NM(line-{i})/T(Reviewer)/C[1 0 0]/L[{} 20 90 60]/Rect[0 0 99 99]/M(D:20260102030405Z)>>", 10. + shift));
        m.add(id + 2, format!("<</Subtype/FreeText/NM(text-{i})/T(Reviewer)/Contents({word} {i})/DA(1 0 0 rg /Helv 12 Tf)/Rect[100 20 180 60]/CL[60 60 100 40]/LE/OpenArrow>>"));
    }
    m.table()
}

const EVERY: [&str; 11] = [
    "/Subtype/Line/NM(a)/T(Reviewer)/C[1 0 0]/L[10 20 60 20]/LE[/None/ClosedArrow]/BS<</W 3/S/D>>/CA .5/Rect[0 0 80 40]/M(D:20260203114501-05'00')",
    "/Subtype/Ink/NM(b)/C[0 0 1]/InkList[[10 10 11 10 12 10 40 10][5 5 6 9]]/Rect[0 0 50 50]",
    "/Subtype/FreeText/NM(c)/Contents<FEFF00480069000D2022>/DA(0 g)/DS(font: Helvetica 14pt; color:#102030)/Rect[20 20 120 80]/RD[20 0 0 10]/CL[5 5 10 30 40 40]/LE/OpenArrow",
    "/Subtype/Square/NM(d)/C[0 1 0 0]/Rect[30 40 10 20]/Border[0 0 2]",
    "/Subtype/Circle/C[.5]/Rect[10 20 30 40]",
    "/Subtype/Polygon/Vertices[0 0 10 0 10 10]/Rect[0 0 10 10]",
    "/Subtype/PolyLine/Vertices[0 0 10 0 10 10]/Rect[0 0 10 10]",
    "/Subtype/Text/Contents(Check \\(two\\)\\nlines)/Rect[5 5 25 25]",
    "/Subtype/Highlight/QuadPoints[10 20 30 20 10 10 30 10]/Rect[10 10 30 20]",
    "/Subtype/Stamp/Name/Approved/Rect[10 10 90 40]",
    "/Subtype/Popup/Rect[0 0 5 5]",
];

fn kinds(doc: &Document) -> Vec<Kind> {
    doc.marks.iter().map(|m| m.kind).collect()
}

#[test]
fn table_and_stream_files_read_the_same_markups() {
    let maker = one_page("", &EVERY);
    let doc = read(&maker.table()).unwrap();
    assert!(!doc.repaired && !doc.limited && doc.skipped == 0);
    assert_eq!(
        kinds(&doc),
        Kind::ALL.map(|k| k.0)
    );
    let line = &doc.marks[0];
    assert_eq!(line.strokes, [[[10., 80.], [60., 80.]]]);
    assert_eq!(
        (line.width, line.opacity, line.dashed, line.color),
        (3., 0.5, true, 0xff0000)
    );
    assert_eq!((line.ends, &*line.date), ([0, 1], "2026-02-03 11:45"));
    // The two points in the middle of a straight stroke are not needed.
    assert_eq!(doc.marks[1].strokes[0], [[10., 90.], [40., 90.]]);
    let text = &doc.marks[2];
    assert_eq!(text.text, "Hi\n\u{2022}");
    assert_eq!((text.color, text.font, text.ends[0]), (0x102030, 14., 1));
    assert_eq!(text.area, Some([[40., 30.], [120., 80.]]));
    assert_eq!(text.strokes[0].len(), 3);
    assert_eq!(doc.marks[3].area, Some([[10., 60.], [30., 80.]]));
    assert_eq!((doc.marks[3].width, doc.marks[3].color), (2., 0xff00ff));
    assert_eq!(doc.marks[7].text, "Check (two)\nlines");
    assert_eq!(doc.marks[8].strokes[0].len(), 5);
    assert_eq!(doc.marks[9].text, "Approved");
    let other = read(&maker.packed()).unwrap();
    assert!(!other.repaired);
    assert_eq!((other.marks, other.pages), (doc.marks, doc.pages));
}

#[test]
fn rotation_crop_and_user_units_follow_the_page_on_screen() {
    let note = "/Subtype/Line/L[30 20 50 20]/Rect[0 0 1 1]";
    let show = |page: &str| {
        let doc = read(&one_page(page, &[note]).table()).unwrap();
        let p = &doc.pages[0];
        ([p.w, p.h], doc.marks[0].strokes[0].clone())
    };
    let crop = "/CropBox[10 10 150 500]";
    assert_eq!(show(""), ([200., 100.], vec![[30., 80.], [50., 80.]]));
    assert_eq!(show(crop), ([140., 90.], vec![[20., 80.], [40., 80.]]));
    let turned = |turn: i32| show(&format!("{crop}/Rotate {turn}"));
    assert_eq!(turned(90), ([90., 140.], vec![[10., 20.], [10., 40.]]));
    assert_eq!(turned(180), ([140., 90.], vec![[120., 10.], [100., 10.]]));
    assert_eq!(turned(-90), ([90., 140.], vec![[80., 120.], [80., 100.]]));
    assert_eq!(turned(270), turned(-90));
    assert_eq!(
        show("/UserUnit 2"),
        ([400., 200.], vec![[60., 160.], [100., 160.]])
    );
    // Unusable boxes fall back to the inherited or default page.
    assert_eq!(show("/CropBox[5 5 5 5]").0, [200., 100.]);
    assert_eq!(show("/MediaBox[0 0 0 0]").0, [612., 792.]);
}

#[test]
fn updates_win_and_replies_join_their_markup() {
    let maker = one_page(
        "",
        &["/Subtype/Line/NM(a)/Contents(old)/L[1 1 9 9]/Rect[0 0 9 9]"],
    );
    let mut bytes = maker.table();
    let at = last_position(&bytes, b"xref\n0").unwrap();
    append(
        &mut bytes,
        &[
            (3, "<</Type/Page/Parent 2 0 R/Annots[12 0 R 11 0 R 10 0 R 13 0 R 14 0 R]>>".into()),
            (10, "<</Subtype/Line/NM(a)/Contents(new)/L[1 1 9 9]/Rect[0 0 9 9]>>".into()),
            (11, "<</Subtype/Text/IRT 10 0 R/T(Joe)/Contents(Fixed)/Rect[0 0 9 9]>>".into()),
            (12, "<</Subtype/Text/IRT 11 0 R/State(Completed)/Rect[0 0 9 9]>>".into()),
            (13, "<</Subtype/Square/T(AutoCAD SHX Text)/Contents(A)/Rect[0 0 9 9]>>".into()),
            (14, "<</Subtype/Square/F 2/Rect[0 0 9 9]>>".into()),
        ],
        Some(at),
    );
    let doc = read(&bytes).unwrap();
    assert_eq!((doc.marks.len(), doc.generated), (1, 1));
    assert_eq!(doc.marks[0].text, "new");
    let words: Vec<_> = doc.marks[0].replies.iter().map(|r| &*r.text).collect();
    assert_eq!(words, ["Completed", "Fixed"]);
    // The same answer without a usable table.
    let broken = String::from_utf8(bytes).unwrap().replace("startxref", "startxxxx");
    let doc = read(broken.as_bytes()).unwrap();
    assert!(doc.repaired);
    assert_eq!((&*doc.marks[0].text, doc.marks[0].replies.len()), ("new", 2));
}

#[test]
fn damaged_tables_are_rebuilt_even_when_objects_are_packed() {
    let maker = one_page("", &EVERY);
    for bytes in [maker.table(), maker.packed()] {
        let good = read(&bytes).unwrap();
        let cut = last_position(&bytes, b"startxref").unwrap();
        let mut moved = b"junk\n".to_vec();
        moved.extend(&bytes);
        for damaged in [&bytes[..cut], &moved[..]] {
            let doc = read(damaged).unwrap();
            assert_eq!(doc.marks, good.marks);
        }
    }
    // An offset that leads to the wrong object.
    let text = String::from_utf8(maker.table()).unwrap();
    let at = position(text.as_bytes(), b"10 0 obj").unwrap();
    let bad = text.replace(&format!("{at:010} 00000 n"), "0000000012 00000 n");
    let doc = read(bad.as_bytes()).unwrap();
    assert!(doc.repaired);
    assert_eq!(doc.marks.len(), 10);
}

#[test]
fn encrypted_and_foreign_files_are_refused() {
    let text = String::from_utf8(one_page("", &EVERY).table()).unwrap();
    let locked = text.replace("/Root 1 0 R", "/Root 1 0 R/Encrypt<</Filter/Standard>>");
    assert_eq!(read(locked.as_bytes()).unwrap_err(), ReadError::Encrypted);
    let hidden = locked.replace("startxref", "start");
    assert_eq!(read(hidden.as_bytes()).unwrap_err(), ReadError::Encrypted);
    assert_eq!(read(b"PK\x03\x04").unwrap_err(), ReadError::NotPdf);
    assert_eq!(read(b"").unwrap_err(), ReadError::NotPdf);
    assert_eq!(read(b"%PDF-1.7\n").unwrap_err(), ReadError::Damaged);
}

#[test]
fn cycles_and_deep_nesting_end() {
    let mut m = Maker::default();
    m.add(1, "<</Type/Catalog/Pages 2 0 R/Outlines 6 0 R/PageLabels 7 0 R>>");
    m.add(2, "<</Type/Pages/Kids[2 0 R 3 0 R 4 0 R 3 0 R]/Parent 2 0 R/MediaBox 5 0 R>>");
    m.add(3, "<</Type/Page/Annots 8 0 R/Rotate 5 0 R>>");
    m.add(4, "<</Type/Pages/Kids[2 0 R]>>");
    m.add(5, "5 0 R");
    m.add(6, "<</First 6 0 R/Next 6 0 R/Dest[3 0 R]/Title(A-1 Plan)>>");
    m.add(7, "<</Kids[7 0 R]/Nums[0 7 0 R]>>");
    m.add(8, "[9 0 R 9 0 R 10 0 R 11 0 R]");
    m.add(9, "<</Subtype/Text/IRT 10 0 R/Contents(x)/Rect[0 0 9 9]>>");
    m.add(10, "<</Subtype/Text/IRT 9 0 R/Contents(y)/Rect[0 0 9 9]>>");
    m.add(11, format!("{}{}", "[".repeat(5000), "]".repeat(5000)));
    for bytes in [m.table(), m.packed()] {
        let doc = read(&bytes).unwrap();
        assert_eq!((doc.pages.len(), doc.marks.len()), (1, 0));
        assert_eq!(doc.pages[0].name, "A-1 Plan");
    }
    // A table that names itself as the previous one, and a missing end.
    let text = String::from_utf8(m.table()).unwrap();
    let at = last_position(text.as_bytes(), b"xref\n0").unwrap();
    let looped = text.replace("/Size 200", &format!("/Size 200/Prev {at}"));
    assert_eq!(read(looped.as_bytes()).unwrap().pages.len(), 1);
}

#[test]
fn truncated_and_altered_files_never_panic() {
    let maker = one_page("/Rotate 90", &EVERY);
    for bytes in [maker.table(), maker.packed(), sample_pdf(3, [90., 80.], 1., "x")] {
        for end in 0..bytes.len() {
            let _ = read(&bytes[..end]);
        }
        let mut seed = 77u32;
        for _ in 0..3000 {
            let mut bad = bytes.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let at = (seed >> 8) as usize % bad.len();
                bad[at] = seed as u8;
            }
            if let Ok(doc) = read(&bad) {
                for mark in &doc.marks {
                    assert!(mark.page < doc.pages.len());
                    let points = mark.strokes.iter().flatten().chain(mark.area.iter().flatten());
                    assert!(points.flatten().all(|n| n.is_finite()));
                }
            }
        }
    }
}

#[test]
fn inflate_reads_all_block_types_and_respects_the_limit() {
    let hex = "78da8550590a802014bcca3b429b65c73132088ca082ae1f69308fc9e8677096b73978b7c87083b5b27b2fa33fdc1ce474e10125b2bfadeb94207660bbecb41473b9b2cab01281686d533114004f81f37701ed43d5688117686b54def6bc3a3c5c5e16af5dfb26ff7998936275fe4ac4d856fcfba714bf00eb89b500";
    let packed: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let text = String::from_utf8(inflate(&packed, 4096).unwrap()).unwrap();
    assert_eq!(text.len(), 522);
    assert!(text.starts_with("beam beam 88 see detail wall wall"));
    assert!(text.ends_with("beam beam see detail roof see detail "));
    assert!(inflate(&packed, 100).unwrap().len() <= 100);
    assert!(inflate(&packed[..60], 4096).unwrap().len() < 522);
    // One literal and a repeat with the fixed codes.
    assert_eq!(inflate(&[0x4b, 0x4c, 0x04, 0x02, 0], 99).unwrap()[..2], *b"aa");
    assert!(inflate(&[7, 0, 0], 99).is_none());
    assert_eq!(inflate(&stored(b"plain"), 99).unwrap(), b"plain");
}

#[test]
fn predictors_restore_each_row() {
    let params = |text: &str| Lexer::new(text.as_bytes(), 0, 99).value(0).unwrap();
    let png = params("<</Predictor 15/Columns 3>>");
    let rows = vec![1, 1, 1, 1, 2, 1, 1, 1, 3, 1, 1, 1, 4, 1, 1, 1];
    let out = unpredict(rows, &png).unwrap();
    assert_eq!(out, [1, 2, 3, 2, 3, 4, 2, 3, 4, 3, 4, 5]);
    let tiff = params("<</Predictor 2/Columns 3>>");
    assert_eq!(unpredict(vec![1, 1, 1, 5, 1], &tiff).unwrap(), [1, 2, 3, 5, 6]);
    assert!(unpredict(vec![0], &params("<</Predictor 12/Columns 4000000000>>")).is_none());
}

#[test]
fn text_dates_and_styles_are_cleaned() {
    let rich = "<?xml version=\"1.0\"?><body><p>Move &amp; <b>raise</b></p><p>Beam&#x20;2 &bad</p></body>";
    assert_eq!(clean(&plain_rich(rich), 99), "Move & raise\nBeam 2 &bad");
    assert_eq!(clean("a\u{7}\r\nb\rc\t", 99), "a\nb\nc");
    assert_eq!(decode_text(b"\x83 caf\xe9"), "\u{2026} caf\u{e9}");
    assert_eq!(date("D:20261301"), "");
    assert_eq!(date("D:20260131"), "2026-01-31");
    assert_eq!(text_style("0 0 1 rg /F 9 Tf", ""), (Some(255), Some(9.)));
    assert_eq!(text_style("1 rg /F x Tf", "color:#zz"), (None, None));
}

#[test]
fn long_strokes_are_reduced_without_moving() {
    let wave: Vec<Point> = (0..50_000)
        .map(|i| [f64::from(i) / 50., (f64::from(i) / 90.).sin() * 30.])
        .collect();
    let thin = &thin_all(vec![wave.clone()])[0];
    assert!((20..=MARK_POINTS).contains(&thin.len()));
    assert_eq!((thin[0], thin.last()), (wave[0], wave.last()));
    let noisy: Vec<Vec<Point>> = (0..900)
        .map(|i| (0..9).map(|k| [f64::from(i), f64::from(k * i % 7)]).collect())
        .collect();
    assert!(thin_all(noisy).iter().map(Vec::len).sum::<usize>() <= MARK_POINTS);
}

/// Set HOMECRAFT_TEST_PROJECTS to a folder of private sample files.
#[test]
fn private_sample_markups() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let count = |folder: &str| {
        let mut files: Vec<_> = std::fs::read_dir(std::path::Path::new(&root).join(folder))
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
            .collect();
        files.sort();
        let mut pages = 0;
        let mut totals = Kind::ALL.map(|k| (k.0, 0));
        let (mut odd, mut generated, mut points) = (0, 0, 0);
        for path in &files {
            let doc = read(&std::fs::read(path).unwrap()).unwrap_or_else(|e| panic!("{e:?}"));
            pages += doc.pages.len();
            odd += doc.skipped + usize::from(doc.limited) + usize::from(doc.repaired);
            generated += doc.generated;
            for mark in &doc.marks {
                totals.iter_mut().find(|t| t.0 == mark.kind).unwrap().1 += 1;
                points += mark.strokes.iter().map(Vec::len).sum::<usize>();
                let page = &doc.pages[mark.page];
                let all = mark.strokes.iter().flatten().chain(mark.area.iter().flatten());
                for p in all {
                    assert!(p[0] > -page.w && p[0] < page.w * 2.);
                    assert!(p[1] > -page.h && p[1] < page.h * 2.);
                }
            }
        }
        let totals: Vec<usize> = totals.iter().map(|t| t.1).collect();
        eprintln!(
            "PDF markup samples: {} files, {pages} pages, {totals:?}, {points} points, {generated} generated, {odd} problems",
            files.len()
        );
        (files.len(), pages, totals, generated, odd)
    };
    assert_eq!(
        count("redline markups"),
        (11, 90, vec![121, 73, 26, 12, 4, 0, 0, 0, 0, 0], 0, 0)
    );
    assert_eq!(
        count("approved plan"),
        (13, 105, vec![0, 3, 1, 0, 0, 0, 0, 0, 0, 0], 283, 0)
    );
}
