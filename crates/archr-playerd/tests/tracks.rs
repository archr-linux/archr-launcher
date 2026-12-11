//! mpv's track-list JSON as the snapshot's tracks.
use archr_player_proto::{Track, MAX_TRACKS};
use archr_playerd::tracks::parse;

/// As mpv 0.38 prints `${track-list}` for an MKV with cover art, two audio
/// tracks and two subtitles (fields it adds and we do not read left in).
const LIST: &str = r#"[
 {"id":1,"type":"video","src-id":0,"image":false,"albumart":false,"default":true,"forced":false,"external":false,"selected":true,"main-selection":0,"ff-index":0,"codec":"h264","demux-w":1280,"demux-h":720},
 {"id":2,"type":"video","albumart":true,"selected":false,"codec":"mjpeg","demux-w":600,"demux-h":600},
 {"id":1,"type":"audio","lang":"por","default":true,"selected":true,"codec":"aac","demux-channel-count":2},
 {"id":2,"type":"audio","lang":"por","title":"Comentário","selected":false,"codec":"aac","demux-channel-count":6},
 {"id":1,"type":"sub","lang":"eng","selected":false,"codec":"subrip"},
 {"id":2,"type":"sub","lang":"spa","title":"Forced","selected":true,"codec":"subrip"}
]"#;

#[test]
fn parse_reads_video_audio_and_subs() {
    let (video, tracks) = parse(LIST);
    let video = video.expect("the selected video track");
    assert_eq!(
        (video.codec.as_str(), video.w, video.h),
        ("h264", 1280, 720)
    );
    let audio: Vec<_> = tracks.iter().filter(|t| t.track == Track::Audio).collect();
    let subs: Vec<_> = tracks.iter().filter(|t| t.track == Track::Sub).collect();
    assert_eq!(audio.len(), 2);
    assert_eq!(subs.len(), 2);
    assert_eq!(audio[0].lang.as_deref(), Some("por"));
    assert_eq!(audio[0].channels, Some(2));
    assert!(audio[0].selected);
    assert_eq!(audio[1].title.as_deref(), Some("Comentário"));
    assert_eq!(audio[1].channels, Some(6));
    assert!(!subs[0].selected && subs[1].selected);
    assert_eq!(subs[1].id, 2);
}

#[test]
fn parse_skips_cover_art_and_bounds_the_list() {
    let art = r#"[{"id":1,"type":"video","albumart":true,"selected":true,"codec":"png","demux-w":500,"demux-h":500},{"id":1,"type":"audio","selected":true}]"#;
    let (video, tracks) = parse(art);
    assert_eq!(video, None);
    assert_eq!(tracks.len(), 1);
    let many: Vec<String> = (1..=100)
        .map(|i| format!(r#"{{"id":{i},"type":"sub","selected":false}}"#))
        .collect();
    let (_, tracks) = parse(&format!("[{}]", many.join(",")));
    assert_eq!(tracks.len(), MAX_TRACKS);
    assert_eq!(parse("not json").1.len(), 0);
}

#[test]
fn sub_langs_follow_the_app_language() {
    use archr_playerd::tracks::sub_langs;
    // mpv's slang: the region tag, the ISO 639-1 code and the 639-2 ones
    // (B and T) files carry ("por" in the .10 test MKV).
    assert_eq!(sub_langs("pt_BR").as_deref(), Some("pt-BR,pt,por"));
    assert_eq!(sub_langs("en_US").as_deref(), Some("en-US,en,eng"));
    assert_eq!(sub_langs("en").as_deref(), Some("en,eng"));
    assert_eq!(sub_langs("es_ES").as_deref(), Some("es-ES,es,spa"));
    assert_eq!(sub_langs("de_DE").as_deref(), Some("de-DE,de,ger,deu"));
    assert_eq!(sub_langs("fr_FR").as_deref(), Some("fr-FR,fr,fre,fra"));
    assert_eq!(sub_langs("zh_CN").as_deref(), Some("zh-CN,zh,chi,zho"));
    assert_eq!(sub_langs("ru_RU").as_deref(), Some("ru-RU,ru,rus"));
    assert_eq!(sub_langs("it_IT").as_deref(), Some("it-IT,it,ita"));
    // pt_BR.UTF-8 (a LANG value) and junk.
    assert_eq!(sub_langs("pt_BR.UTF-8").as_deref(), Some("pt-BR,pt,por"));
    assert_eq!(sub_langs(""), None);
    assert_eq!(sub_langs("x,y"), None);
}

#[test]
fn unselected_video_track_still_says_the_stream_has_video() {
    // A radio is opened with vid=no: mpv lists its video track unselected.
    // The app must still learn the station carries video (S09f, KPlayer's
    // radio.h:780); cover art stays out.
    let radio = r#"[{"id":1,"type":"video","albumart":true,"selected":false,"codec":"mjpeg"},{"id":2,"type":"video","albumart":false,"selected":false,"codec":"h264","demux-w":640,"demux-h":360},{"id":1,"type":"audio","selected":true,"codec":"aac"}]"#;
    let video = parse(radio).0.expect("the stream's video track");
    assert_eq!((video.codec.as_str(), video.w, video.h), ("h264", 640, 360));
    // A selected track wins over an earlier unselected one.
    let both = r#"[{"id":1,"type":"video","selected":false,"codec":"vp9","demux-w":320,"demux-h":180},{"id":2,"type":"video","selected":true,"codec":"h264","demux-w":1280,"demux-h":720}]"#;
    assert_eq!(parse(both).0.unwrap().codec, "h264");
}

/// As libmpv 0.38 on .14 lists DW English's master playlist (five sizes,
/// each twice: the "-b" backup host), audio muxed in each variant.
pub const DW: &str = r#"[
 {"id":1,"type":"video","selected":false,"codec":"h264","demux-w":480,"demux-h":270,"hls-bitrate":1061313},
 {"id":1,"type":"audio","selected":false,"codec":"aac","hls-bitrate":1061313},
 {"id":2,"type":"video","selected":false,"codec":"h264","demux-w":480,"demux-h":270,"hls-bitrate":1061313},
 {"id":2,"type":"audio","selected":false,"codec":"aac","hls-bitrate":1061313},
 {"id":3,"type":"video","selected":false,"codec":"h264","demux-w":640,"demux-h":360,"hls-bitrate":1661313},
 {"id":3,"type":"audio","selected":false,"codec":"aac","hls-bitrate":1661313},
 {"id":4,"type":"video","selected":false,"codec":"h264","demux-w":640,"demux-h":360,"hls-bitrate":1661313},
 {"id":4,"type":"audio","selected":false,"codec":"aac","hls-bitrate":1661313},
 {"id":5,"type":"video","selected":false,"codec":"h264","demux-w":960,"demux-h":540,"hls-bitrate":2141313},
 {"id":5,"type":"audio","selected":false,"codec":"aac","hls-bitrate":2141313},
 {"id":6,"type":"video","selected":false,"codec":"h264","demux-w":960,"demux-h":540,"hls-bitrate":2141313},
 {"id":6,"type":"audio","selected":false,"codec":"aac","hls-bitrate":2141313},
 {"id":7,"type":"video","selected":false,"codec":"h264","demux-w":1280,"demux-h":720,"hls-bitrate":4061313},
 {"id":7,"type":"audio","selected":false,"codec":"aac","hls-bitrate":4061313},
 {"id":8,"type":"video","selected":false,"codec":"h264","demux-w":1280,"demux-h":720,"hls-bitrate":4061313},
 {"id":8,"type":"audio","selected":false,"codec":"aac","hls-bitrate":4061313},
 {"id":9,"type":"video","selected":true,"codec":"h264","demux-w":1920,"demux-h":1080,"hls-bitrate":6221313},
 {"id":9,"type":"audio","selected":true,"codec":"aac","hls-bitrate":6221313},
 {"id":10,"type":"video","selected":false,"codec":"h264","demux-w":1920,"demux-h":1080,"hls-bitrate":6221313},
 {"id":10,"type":"audio","selected":false,"codec":"aac","hls-bitrate":6221313}
]"#;

#[test]
fn hls_variants_one_per_size_tallest_first() {
    use archr_playerd::tracks::hls_variants;
    let v = hls_variants(DW);
    let sizes: Vec<(u32, Option<u32>)> =
        v.iter().map(|v| (v.size.height, v.size.bitrate)).collect();
    assert_eq!(
        sizes,
        [
            (1080, Some(6221313)),
            (720, Some(4061313)),
            (540, Some(2141313)),
            (360, Some(1661313)),
            (270, Some(1061313)),
        ]
    );
    // The first of each pair (the main host), its audio by the same
    // bitrate (muxed: switching both reads one variant only).
    assert_eq!((v[3].video, v[3].audio), (3, Some(3)));
    assert_eq!((v[0].video, v[0].audio), (9, Some(9)));
    assert!(v[0].selected && !v[1].selected);
    assert!(v.iter().all(|v| v.size.path.is_none()));
    // A plain file (no hls-bitrate) and a stream with one size offer no
    // choice.
    assert!(hls_variants(LIST).is_empty());
    let one = r#"[{"id":1,"type":"video","selected":true,"demux-h":1080,"hls-bitrate":5000000},{"id":1,"type":"audio","selected":true,"hls-bitrate":5000000}]"#;
    assert!(hls_variants(one).is_empty());
    // Audio in its own group (no audio of the variant's bitrate): video
    // only, the audio left as mpv chose it.
    let split = r#"[{"id":1,"type":"video","demux-h":720,"hls-bitrate":3000000},{"id":2,"type":"video","demux-h":360,"hls-bitrate":800000},{"id":1,"type":"audio","hls-bitrate":128000}]"#;
    let v = hls_variants(split);
    assert_eq!(v.len(), 2);
    assert_eq!(v[1].audio, None);
    assert!(hls_variants("not json").is_empty());
}

#[test]
fn hls_variants_keep_sizes_mpv_could_not_name() {
    use archr_playerd::tracks::hls_variants;
    // .14, DW, one opening in four: at on_preloaded FFmpeg had not probed
    // most streams ("unspecified size"), nine of ten without demux-h. A
    // bitrate is one size whether or not either copy was named; the ones
    // nothing names stay (height 0), by bitrate, highest first.
    let list = r#"[
     {"id":1,"type":"video","hls-bitrate":1061313},{"id":2,"type":"video","hls-bitrate":1061313},
     {"id":3,"type":"video","hls-bitrate":1661313},{"id":4,"type":"video","hls-bitrate":1661313},
     {"id":5,"type":"video","hls-bitrate":2141313},{"id":6,"type":"video","demux-h":540,"hls-bitrate":2141313},
     {"id":7,"type":"video","hls-bitrate":4061313},{"id":8,"type":"video","hls-bitrate":4061313},
     {"id":9,"type":"video","selected":true,"hls-bitrate":6221313},{"id":10,"type":"video","hls-bitrate":6221313}
    ]"#;
    let v = hls_variants(list);
    let got: Vec<(u32, Option<u32>, i64)> = v
        .iter()
        .map(|v| (v.size.height, v.size.bitrate, v.video))
        .collect();
    assert_eq!(
        got,
        [
            (0, Some(6221313), 9),
            (0, Some(4061313), 7),
            (540, Some(2141313), 6),
            (0, Some(1661313), 3),
            (0, Some(1061313), 1),
        ]
    );
    assert!(v[0].selected);
    // A named copy gives its pair the size, whichever comes first.
    let list = r#"[{"id":1,"type":"video","demux-h":720,"hls-bitrate":3000000},{"id":2,"type":"video","hls-bitrate":3000000},{"id":3,"type":"video","demux-h":360,"hls-bitrate":800000}]"#;
    let heights: Vec<u32> = hls_variants(list).iter().map(|v| v.size.height).collect();
    assert_eq!(heights, [720, 360]);
}
