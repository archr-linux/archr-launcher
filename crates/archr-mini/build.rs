//! Bakes the Fusion Pixel 10 and 12 px subsets (fonts/f10.json, f12.json,
//! the mock-ups' own extract, SIL OFL 1.1) into static tables: no font file
//! is read and nothing is parsed at run time.
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("fonts.rs");
    let mut code = String::new();
    for size in [10, 12] {
        let file = format!("fonts/f{size}.json");
        println!("cargo:rerun-if-changed={file}");
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let mut glyphs: Vec<(u32, Vec<i64>, Vec<u8>)> = json["glyphs"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(cp, g)| {
                let g = g.as_array().unwrap();
                let nums = g[..5].iter().map(|n| n.as_i64().unwrap()).collect();
                let hex = g[5].as_str().unwrap();
                let bits = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
                    .collect();
                (cp.parse().unwrap(), nums, bits)
            })
            .collect();
        glyphs.sort_by_key(|g| g.0);
        let mut bits = Vec::new();
        let mut table = String::new();
        for (cp, n, b) in &glyphs {
            write!(
                table,
                "Glyph{{cp:{cp},advance:{},w:{},h:{},x:{},y:{},at:{}}},",
                n[0],
                n[1],
                n[2],
                n[3],
                n[4],
                bits.len()
            )
            .unwrap();
            bits.extend_from_slice(b);
        }
        writeln!(
            code,
            "pub static F{size}: Font = Font {{ ascent: {}, descent: {}, glyphs: &[{table}], bits: &{bits:?} }};",
            json["ascent"], json["descent"]
        )
        .unwrap();
    }
    fs::write(out, code).unwrap();
}
