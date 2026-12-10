//! The daemon's memory housekeeping (follow-up n), what runs on the host.

#[test]
fn only_code_mappings_are_dropped() {
    use archr_playerd::mem::droppable;
    let code = "7f8a000000-7f8a400000 r-xp 00000000 b3:02 1234 /usr/lib/libmali.so.1.9.0";
    assert_eq!(droppable(code), Some((0x7f8a000000, 0x400000)));
    for line in [
        // RELRO: read-only now, written by the loader before.
        "7f8a400000-7f8a410000 r--p 00400000 b3:02 1234 /usr/lib/libmali.so.1.9.0",
        "7f8a410000-7f8a420000 rw-p 00410000 b3:02 1234 /usr/lib/libmali.so.1.9.0",
        "7f8b000000-7f8b100000 rw-p 00000000 00:00 0 [heap]",
        "7f8b100000-7f8b200000 r-xp 00000000 00:00 0",
        "7fff000000-7fff002000 r-xp 00000000 00:00 0 [vdso]",
        "7f8c000000-7f8c100000 rwxp 00000000 b3:02 99 /usr/lib/jit.so",
        "garbage",
    ] {
        assert_eq!(droppable(line), None, "{line}");
    }
}
