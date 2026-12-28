//! The status line's items (clock, Bluetooth, Wi-Fi, battery, percent)
//! stand one gap apart and on one line, at every screen size: measured on
//! the drawn grid, ink box by ink box.
use archr_mini::{
    grid::Grid,
    ui::{self, StatusLine, STATUS_GAP},
};

/// The ink boxes on the right half of the status band, left to right:
/// columns with ink, split where 3 or more columns in a row have none.
fn items(g: &Grid) -> Vec<((i32, i32), (i32, i32))> {
    let inked = |x: i32, y: i32| g.px[(y * g.w + x) as usize] != 0;
    let mut out: Vec<((i32, i32), (i32, i32))> = Vec::new();
    let mut blank = 99;
    for x in g.w / 2..g.w {
        let rows: Vec<i32> = (0..15).filter(|&y| inked(x, y)).collect();
        if rows.is_empty() {
            blank += 1;
            continue;
        }
        let (top, bottom) = (rows[0], rows[rows.len() - 1] + 1);
        match out.last_mut() {
            Some(((_, right), (t, b))) if blank < 3 => {
                *right = x + 1;
                *t = (*t).min(top);
                *b = (*b).max(bottom);
            }
            _ => out.push(((x, x + 1), (top, bottom))),
        }
        blank = 0;
    }
    out
}

#[test]
fn status_items_are_evenly_spaced_and_on_one_line() {
    let sizes = [(640, 480), (720, 720), (1024, 768), (480, 320)];
    for ((w, h), large) in sizes.into_iter().flat_map(|s| [(s, false), (s, true)]) {
        for line in [
            StatusLine {
                clock: "08:33".into(),
                battery: Some((99, false)),
                wifi: Some(3),
                bluetooth: true,
            },
            StatusLine {
                clock: "14:32".into(),
                battery: Some((7, true)),
                wifi: Some(1),
                bluetooth: false,
            },
        ] {
            let mut g = Grid::new(w, h, large);
            ui::status(&mut g, "", &line);
            let found = items(&g);
            let want = 4 + usize::from(line.bluetooth);
            assert_eq!(found.len(), want, "{w}x{h} {line:?}: {found:?}");
            for pair in found.windows(2) {
                let gap = pair[1].0 .0 - pair[0].0 .1;
                assert_eq!(gap, STATUS_GAP, "{w}x{h} {line:?}: {found:?}");
            }
            let (_, rows) = found[0];
            for (_, other) in &found {
                assert_eq!(*other, rows, "{w}x{h} {line:?}: {found:?}");
            }
            // Four pixels of margin to the advance box of the percent: its
            // ink ends one column earlier.
            assert_eq!(found[found.len() - 1].0 .1, g.w - 5, "{w}x{h}");
        }
    }
}
