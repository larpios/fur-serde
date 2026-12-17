use std::fs;
use std::path::{Path, PathBuf};

use fur_serde::furnace::{FurSong, parse_fui, parse_fur};
use fur_serde::writer::{write_fui, write_fur};

fn fixtures(dir: &str, ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn normalize_song(s: &mut FurSong) {
    s.subsong_ptrs.clear();
    s.chip_flags_ptrs.clear();
    s.asset_dir_ptrs.clear();
    s.instrument_ptrs.clear();
    s.wavetable_ptrs.clear();
    s.sample_ptrs.clear();
    s.pattern_ptrs.clear();
    s.groove_ptrs.clear();
    s.compat_flags_ptr = None;
    s.comments_ptr = None;
}

fn check_fur(path: &Path) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let orig = parse_fur(&data).map_err(|e| format!("parse: {e}"))?;
    let written = write_fur(&orig);
    let back = parse_fur(&written).map_err(|e| format!("reparse: {e}"))?;
    let mut a = orig;
    let mut b = back;
    normalize_song(&mut a);
    normalize_song(&mut b);
    if a == b {
        return Ok(());
    }
    let mut a_song = a.clone();
    let mut b_song = b.clone();
    a_song.instruments.clear();
    b_song.instruments.clear();
    if a_song != b_song {
        return Err(format!(
            "song mismatch\n  orig: {}\n  back: {}",
            brief_song(&a_song),
            brief_song(&b_song)
        ));
    }
    for i in 0..a.instruments.len().max(b.instruments.len()) {
        let ai = a.instruments.get(i);
        let bi = b.instruments.get(i);
        if ai != bi {
            return Err(format!(
                "instrument[{i}] mismatch fields=[{}]\n  orig: {}\n  back: {}",
                match (ai, bi) {
                    (Some(x), Some(y)) => diff_ins(x, y),
                    _ => "presence".into(),
                },
                ai.map(brief_ins).unwrap_or_else(|| "<none>".into()),
                bi.map(brief_ins).unwrap_or_else(|| "<none>".into())
            ));
        }
    }
    Err("unknown mismatch".into())
}

fn diff_ins(
    a: &fur_serde::instrument::Instrument,
    b: &fur_serde::instrument::Instrument,
) -> String {
    let mut v = Vec::new();
    macro_rules! chk {
        ($f:ident) => {
            if a.$f != b.$f {
                v.push(stringify!($f));
            }
        };
    }
    chk!(format);
    chk!(format_version);
    chk!(embedded_version);
    chk!(kind);
    chk!(name);
    chk!(fm);
    chk!(operators);
    chk!(game_boy);
    chk!(c64);
    chk!(amiga);
    chk!(standard);
    chk!(operator_macros);
    chk!(opl_drums);
    chk!(namco163);
    chk!(fds);
    chk!(wave_synth);
    chk!(multipcm);
    chk!(sound_unit);
    chk!(es5506);
    chk!(snes);
    chk!(x1_010);
    chk!(nes_sample_map);
    chk!(esfm);
    chk!(power_noise);
    chk!(sid2);
    chk!(sid3);
    chk!(klattsch);
    chk!(sample_refs);
    chk!(wavetable_refs);
    chk!(unknown_features);
    v.join(",")
}

fn brief_ins(i: &fur_serde::instrument::Instrument) -> String {
    format!(
        "format={:?} fv={} ev={:?} kind={} name={:?} fm={:?} std={:?}",
        i.format, i.format_version, i.embedded_version, i.kind, i.name, i.fm, i.standard.macros[1]
    )
}

fn brief_song(s: &FurSong) -> String {
    format!(
        "v={} tune={} auto={} mvol={} tch={} chips={:?} patch={} subsongs={:?} flags={:?} wav={} samp={} pats={:?} grooves={:?} name={:?} author={:?} sys={:?} cat={:?} comments={:?} compat={:?}",
        s.version,
        s.tuning,
        s.auto_system,
        s.master_volume,
        s.total_channels,
        s.chips,
        s.patchbay.len(),
        s.subsongs,
        s.chip_flags,
        s.wavetables.len(),
        s.samples.len(),
        s.patterns.first(),
        s.grooves,
        s.name,
        s.author,
        s.system_name,
        s.category,
        s.comments,
        s.compat_defaults
    )
}

fn check_fui(path: &Path) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let orig = parse_fui(&data, 0).map_err(|e| format!("parse: {e}"))?;
    let written = write_fui(&orig);
    let back = parse_fui(&written, 0).map_err(|e| format!("reparse: {e}"))?;
    if orig == back {
        Ok(())
    } else {
        Err(format!(
            "instrument mismatch fields=[{}]\n  orig: {}\n  back: {}",
            diff_ins(&orig, &back),
            brief_ins(&orig),
            brief_ins(&back)
        ))
    }
}

#[test]
fn roundtrip_fur_fixtures() {
    let mut failures = Vec::new();
    let mut files = fixtures("tests/fixtures", "fur");
    files.extend(fixtures("tests/fixtures/fur", "fur"));
    assert!(!files.is_empty());
    for path in files {
        if let Err(e) = check_fur(&path) {
            failures.push(format!("{}: {e}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "roundtrip failures:\n{}",
        failures.join("\n\n")
    );
}

#[test]
fn roundtrip_fui_fixtures() {
    let mut failures = Vec::new();
    let files = fixtures("tests/fixtures/fui", "fui");
    assert!(!files.is_empty());
    for path in files {
        if let Err(e) = check_fui(&path) {
            failures.push(format!("{}: {e}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "roundtrip failures:\n{}",
        failures.join("\n\n")
    );
}
