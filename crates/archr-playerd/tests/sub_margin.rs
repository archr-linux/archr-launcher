use archr_playerd::engine::sub_margin_y;

/// mpv places a text subtitle `sub-margin-y` scaled pixels above the
/// bottom, a scaled pixel being the shown video's height / 720: a 640x360
/// video letterboxed in 640x480 put the line 125 px up instead of 152 and
/// over the progress bar (walk on the .10, step 15, u3).
#[test]
fn the_lift_is_counted_on_the_video_shown_not_the_window() {
    // The controls take 316 per mille of 480 lines: 152 px.
    let m = sub_margin_y(316, 480, Some(360));
    let up = f64::from(m) * 360. / 720.;
    let want = 316. * 480. / 1000. + 22. * 360. / 720.;
    assert!((up - want).abs() <= 1.0, "{m}: {up} px up, want {want}");
}

#[test]
fn a_video_that_fills_the_window_keeps_the_old_count() {
    assert_eq!(sub_margin_y(316, 480, Some(480)), 22 + 316 * 720 / 1000);
    assert_eq!(sub_margin_y(316, 480, None), 22 + 316 * 720 / 1000);
    assert_eq!(sub_margin_y(0, 480, Some(360)), 22, "mpv's own margin");
}
