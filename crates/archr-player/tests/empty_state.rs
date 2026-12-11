//! The empty state laid out inside an area: a list beside a side card
//! keeps its texts in its own column, wrapped, never under the card
//! (Rádio › Minhas on .14, owner 2026-12-11).
use archr_player::screens::empty::layout;

#[test]
fn texts_stay_inside_the_area_and_wrap() {
    // 8 px per character; the area is the list column, 400 px wide.
    let measure = |_: usize, s: &str| s.chars().count() as i32 * 8;
    let area = (16, 96, 400, 300); // x, top, width, bottom
    let hint = "Ponha arquivos .pls, .m3u ou .asx em /storage/roms/radios";
    let l = layout(
        area,
        40,
        &[("Nenhuma estação sua", 24), (hint, 18)],
        measure,
    );
    let (x, _, w, _) = area;
    assert!(l.icon_x >= x && l.icon_x + 40 <= x + w, "{:?}", l.icon_x);
    assert!(l.lines.len() >= 3, "the hint wraps: {:?}", l.lines);
    for (text, lx, lw, _, _) in &l.lines {
        assert!(
            *lx >= x && lx + lw <= x + w,
            "{text:?} at {lx}+{lw} leaves {x}+{w}"
        );
        assert!(measure(0, text) <= *lw, "{text:?} wider than its box");
    }
}
