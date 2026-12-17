//! Serializer for `.fur` modules and `.fui` instruments.
//!
//! The writer emits the legacy `INFO` song layout and the matching legacy or
//! feature-based instrument blocks. Re-parsing the output reproduces the
//! parsed data model.

use crate::furnace::*;
use crate::instrument::*;

fn w_u8(b: &mut Vec<u8>, v: u8) {
    b.push(v);
}
fn w_i8(b: &mut Vec<u8>, v: i8) {
    b.push(v as u8);
}
fn w_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn w_i16(b: &mut Vec<u8>, v: i16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn w_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn w_i32(b: &mut Vec<u8>, v: i32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn w_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn w_bool(b: &mut Vec<u8>, v: bool) {
    b.push(u8::from(v));
}
fn w_str(b: &mut Vec<u8>, s: &str) {
    b.extend_from_slice(s.as_bytes());
    b.push(0);
}

#[derive(Clone, Copy)]
enum PtrEntry {
    Zero,
    Item(usize),
}

fn plan_ptrs(ptr_vec: &[u32], items: usize) -> Vec<PtrEntry> {
    let mut out = Vec::new();
    let mut next = 0usize;
    if ptr_vec.is_empty() {
        for i in 0..items {
            out.push(PtrEntry::Item(i));
        }
    } else {
        for &p in ptr_vec {
            if p != 0 && next < items {
                out.push(PtrEntry::Item(next));
                next += 1;
            } else {
                out.push(PtrEntry::Zero);
            }
        }
        while next < items {
            out.push(PtrEntry::Item(next));
            next += 1;
        }
    }
    out
}

fn push_ptr_block(
    info: &mut Vec<u8>,
    blocks: &mut Vec<u8>,
    pending: &mut Vec<(usize, usize)>,
    block: Option<Vec<u8>>,
) {
    let pos = info.len();
    info.extend_from_slice(&[0u8; 4]);
    if let Some(b) = block {
        let rel = blocks.len();
        blocks.extend_from_slice(&b);
        pending.push((pos, rel));
    }
}

fn legacy_chip_byte(c: &ChipInfo) -> u8 {
    match c.id {
        0x9b if c.channels == 5 => 0xa9,
        0xa5 if c.channels == 13 => 0x09,
        0xa6 if c.channels == 16 => 0x49,
        id => id as u8,
    }
}

fn write_compat_first(b: &mut Vec<u8>, c: &CompatFlags) {
    w_bool(b, c.limit_slides);
    w_u8(b, c.linear_pitch);
    w_u8(b, c.loop_modality);
    w_bool(b, c.proper_noise_layout);
    w_bool(b, c.wave_duty_is_vol);
    w_bool(b, c.reset_macro_on_porta);
    w_bool(b, c.legacy_volume_slides);
    w_bool(b, c.compatible_arpeggio);
    w_bool(b, c.note_off_resets_slides);
    w_bool(b, c.target_resets_slides);
    w_bool(b, c.arp_non_porta);
    w_bool(b, c.alg_macro_behavior);
    w_bool(b, c.broken_shortcut_slides);
    w_bool(b, c.ignore_duplicate_slides);
    w_bool(b, c.stop_porta_on_note_off);
    w_bool(b, c.continuous_vibrato);
    w_bool(b, c.broken_dac_mode);
    w_bool(b, c.one_tick_cut);
    w_bool(b, c.new_ins_triggers_in_porta);
    w_bool(b, c.arp0_reset);
}

fn write_compat_extended(b: &mut Vec<u8>, c: &CompatFlags) {
    w_bool(b, c.broken_speed_sel);
    w_bool(b, c.no_slides_on_first_tick);
    w_bool(b, c.row_resets_arp_pos);
    w_bool(b, c.ignore_jump_at_end);
    w_bool(b, c.buggy_porta_after_slide);
    w_bool(b, c.gb_ins_affects_envelope);
    w_bool(b, c.shared_ext_stat);
    w_bool(b, c.ignore_dac_mode_outside_intended_channel);
    w_bool(b, c.e1e2_also_take_priority);
    w_bool(b, c.new_sega_pcm);
    w_bool(b, c.fb_porta_pause);
    w_bool(b, c.sn_duty_reset);
    w_bool(b, c.pitch_macro_is_linear);
    w_u8(b, c.pitch_slide_speed);
    w_bool(b, c.old_octave_boundary);
    w_bool(b, c.no_opn2_vol);
    w_bool(b, c.new_volume_scaling);
    w_bool(b, c.vol_macro_linger);
    w_bool(b, c.broken_out_vol);
    w_bool(b, c.e1e2_stop_on_same_note);
    w_bool(b, c.broken_porta_arp);
    w_bool(b, c.sn_no_low_periods);
    w_u8(b, c.delay_behavior);
    w_u8(b, c.jump_treatment);
    w_bool(b, c.disable_sample_macro);
    w_bool(b, c.broken_out_vol2);
    w_bool(b, c.old_arp_strategy);
    w_u8(b, 0);
}

fn write_compat_late(b: &mut Vec<u8>, c: &CompatFlags) {
    w_bool(b, c.broken_porta_legato);
    w_bool(b, c.broken_fm_off);
    w_bool(b, c.pre_note_no_effect);
    w_bool(b, c.old_dpcm);
    w_bool(b, c.reset_arp_phase_on_new_note);
    w_bool(b, c.ceil_volume_scaling);
    w_bool(b, c.old_always_set_volume);
    w_bool(b, c.old_sample_offset);
}

/// Serializes a parsed [`FurSong`] into a `.fur` file.
pub fn write_fur(song: &FurSong) -> Vec<u8> {
    let version = song.version;
    let mut info: Vec<u8> = Vec::new();
    let mut blocks: Vec<u8> = Vec::new();
    let mut pending: Vec<(usize, usize)> = Vec::new();

    let plan_inst = plan_ptrs(&song.instrument_ptrs, song.instruments.len());
    let plan_wave = plan_ptrs(&song.wavetable_ptrs, song.wavetables.len());
    let plan_sample = plan_ptrs(&song.sample_ptrs, song.samples.len());
    let plan_pat = plan_ptrs(&song.pattern_ptrs, song.patterns.len());
    let plan_chip_flags = plan_ptrs(&song.chip_flags_ptrs, song.chip_flags.len());
    let plan_subsong = if version >= 95 {
        plan_ptrs(&song.subsong_ptrs, song.subsongs.len().saturating_sub(1))
    } else {
        Vec::new()
    };
    // Furnace always expects three asset directory blocks (instrument,
    // wavetable, sample), even when they are empty.
    let plan_asset: Vec<PtrEntry> = vec![PtrEntry::Item(0), PtrEntry::Item(1), PtrEntry::Item(2)];

    info.extend_from_slice(b"INFO");
    w_u32(&mut info, 0); // block size (ignored)
    w_u8(&mut info, 0); // old time base
    let sub0 = song.subsongs.first().cloned().unwrap_or_default();
    w_u8(&mut info, sub0.speeds.values[0]);
    w_u8(
        &mut info,
        if sub0.speeds.len >= 2 {
            sub0.speeds.values[1]
        } else {
            sub0.speeds.values[0]
        },
    );
    w_u8(&mut info, sub0.arp_len);
    w_f32(&mut info, sub0.hz);
    w_i16(&mut info, sub0.pattern_length as i16);
    w_i16(&mut info, sub0.orders_length as i16);
    w_u8(&mut info, sub0.highlight_a);
    w_u8(&mut info, sub0.highlight_b);
    w_i16(&mut info, plan_inst.len() as i16);
    w_i16(&mut info, plan_wave.len() as i16);
    w_i16(&mut info, plan_sample.len() as i16);
    w_i32(&mut info, plan_pat.len() as i32);

    // 32 legacy chip bytes
    for i in 0..DIV_MAX_CHIPS {
        let id = song.chips.get(i).map(legacy_chip_byte).unwrap_or(0);
        w_u8(&mut info, id);
    }
    // System volumes
    for i in 0..DIV_MAX_CHIPS {
        let v = if let Some(c) = song.chips.get(i) {
            let factor = if version < 59 && c.id == 0x06 {
                4.0
            } else {
                1.0
            };
            (c.volume * factor * 64.0).round().clamp(-128.0, 127.0) as i8
        } else {
            0
        };
        w_i8(&mut info, v);
    }
    // System pans
    for i in 0..DIV_MAX_CHIPS {
        let v = if let Some(c) = song.chips.get(i) {
            (c.pan * 127.0).round().clamp(-128.0, 127.0) as i8
        } else {
            0
        };
        w_i8(&mut info, v);
    }
    // System property pointers
    for i in 0..DIV_MAX_CHIPS {
        let entry = if version >= 119 && i < song.chips.len() && i < plan_chip_flags.len() {
            plan_chip_flags[i]
        } else {
            PtrEntry::Zero
        };
        let block = match entry {
            PtrEntry::Item(k) => song.chip_flags.get(k).map(encode_flag_block),
            PtrEntry::Zero => None,
        };
        push_ptr_block(&mut info, &mut blocks, &mut pending, block);
    }

    w_str(&mut info, &song.name);
    w_str(&mut info, &song.author);
    if version >= 33 {
        w_f32(&mut info, song.tuning);
    } else {
        w_u32(&mut info, 0);
    }
    if version >= 37 {
        write_compat_first(&mut info, &song.compat_defaults);
    } else {
        info.extend_from_slice(&[0u8; 20]);
    }

    for entry in &plan_inst {
        let block = match *entry {
            PtrEntry::Item(k) => song
                .instruments
                .get(k)
                .map(|ins| encode_instrument_block(ins, version)),
            PtrEntry::Zero => None,
        };
        push_ptr_block(&mut info, &mut blocks, &mut pending, block);
    }
    for entry in &plan_wave {
        let block = match *entry {
            PtrEntry::Item(k) => song.wavetables.get(k).map(encode_wave_block),
            PtrEntry::Zero => None,
        };
        push_ptr_block(&mut info, &mut blocks, &mut pending, block);
    }
    for entry in &plan_sample {
        let block = match *entry {
            PtrEntry::Item(k) => song.samples.get(k).map(encode_sample_block),
            PtrEntry::Zero => None,
        };
        push_ptr_block(&mut info, &mut blocks, &mut pending, block);
    }
    for entry in &plan_pat {
        let block = match *entry {
            PtrEntry::Item(k) => song
                .patterns
                .get(k)
                .map(|p| encode_pattern_block(p, version)),
            PtrEntry::Zero => None,
        };
        push_ptr_block(&mut info, &mut blocks, &mut pending, block);
    }

    let tchans = song.total_channels as usize;
    let orders_len = sub0.orders_length as usize;
    for c in 0..tchans {
        for o in 0..orders_len {
            let v = sub0
                .orders
                .get(c)
                .and_then(|row| row.get(o))
                .copied()
                .unwrap_or(0);
            w_u8(&mut info, v);
        }
    }
    for c in 0..tchans {
        let v = sub0.effect_columns.get(c).copied().unwrap_or(1);
        w_u8(&mut info, v.clamp(1, DIV_MAX_EFFECTS as u8));
    }
    if version >= 39 {
        for c in 0..tchans {
            let show = sub0.chan_show.get(c).copied().unwrap_or(false);
            let osc = sub0.chan_show_chan_osc.get(c).copied().unwrap_or(false);
            w_u8(&mut info, (show as u8) | ((osc as u8) << 1));
        }
        for c in 0..tchans {
            w_u8(&mut info, sub0.chan_collapse.get(c).copied().unwrap_or(0));
        }
        for c in 0..tchans {
            w_str(
                &mut info,
                sub0.chan_name.get(c).map(String::as_str).unwrap_or(""),
            );
        }
        for c in 0..tchans {
            w_str(
                &mut info,
                sub0.chan_short_name
                    .get(c)
                    .map(String::as_str)
                    .unwrap_or(""),
            );
        }
    }
    if version >= 40 {
        w_str(&mut info, &song.comments);
    }
    if version >= 59 {
        w_f32(&mut info, song.master_volume);
    }
    if version >= 70 {
        write_compat_extended(&mut info, &song.compat_defaults);
    }
    if version >= 96 {
        w_i16(&mut info, sub0.virtual_tempo_numerator as i16);
        w_i16(&mut info, sub0.virtual_tempo_denominator as i16);
    } else if version >= 70 {
        w_u32(&mut info, 0);
    }
    if version >= 96 {
        w_str(&mut info, &sub0.name);
        w_str(&mut info, &sub0.notes);
    }
    if version >= 95 {
        w_u8(&mut info, plan_subsong.len() as u8);
        w_u8(&mut info, 0);
        w_u8(&mut info, 0);
        w_u8(&mut info, 0);
        for entry in &plan_subsong {
            let block = match *entry {
                PtrEntry::Item(k) => song
                    .subsongs
                    .get(k + 1)
                    .map(|s| encode_song_block(s, version)),
                PtrEntry::Zero => None,
            };
            push_ptr_block(&mut info, &mut blocks, &mut pending, block);
        }
        if version == 95 {
            w_str(&mut info, &sub0.name);
            w_str(&mut info, &sub0.notes);
        }
    }
    if version >= 103 {
        w_str(&mut info, &song.system_name);
        w_str(&mut info, &song.category);
        w_str(&mut info, &song.name_j);
        w_str(&mut info, &song.author_j);
        w_str(&mut info, &song.system_name_j);
        w_str(&mut info, &song.category_j);
    }
    if version >= 135 {
        for c in &song.chips {
            w_f32(&mut info, c.volume);
            w_f32(&mut info, c.pan);
            w_f32(&mut info, c.pan_front_rear);
        }
        w_u32(&mut info, song.patchbay.len() as u32);
        for &p in &song.patchbay {
            w_u32(&mut info, p);
        }
    }
    if version >= 136 {
        w_u8(&mut info, song.patchbay_auto);
    }
    if version >= 138 {
        write_compat_late(&mut info, &song.compat_defaults);
    }
    if version >= 139 {
        w_u8(&mut info, sub0.speeds.len);
        for i in 0..16 {
            w_u8(&mut info, sub0.speeds.values[i]);
        }
        w_u8(&mut info, song.grooves.len() as u8);
        for g in &song.grooves {
            w_u8(&mut info, g.len);
            for i in 0..16 {
                w_u8(&mut info, g.values[i] as u8);
            }
        }
    }
    if version >= 156 {
        for entry in &plan_asset {
            let block = match *entry {
                PtrEntry::Item(k) => {
                    if k == 0 {
                        Some(encode_adir_block(&song.asset_dirs))
                    } else {
                        Some(encode_adir_block(&[]))
                    }
                }
                PtrEntry::Zero => None,
            };
            push_ptr_block(&mut info, &mut blocks, &mut pending, block);
        }
    }

    let base = 24 + info.len();
    for (pos, rel) in pending {
        let val = (base + rel) as u32;
        info[pos..pos + 4].copy_from_slice(&val.to_le_bytes());
    }

    let mut out = Vec::with_capacity(24 + info.len() + blocks.len());
    out.extend_from_slice(FUR_MAGIC);
    w_u16(&mut out, version);
    w_u16(&mut out, 0);
    w_u32(&mut out, 24);
    out.extend_from_slice(&info);
    out.extend_from_slice(&blocks);
    out
}

fn encode_song_block(s: &SubSong, version: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"SONG");
    w_u32(&mut b, 0);
    w_u8(&mut b, 0);
    let speed1 = s.speeds.values[0];
    let speed2 = if s.speeds.len >= 2 {
        s.speeds.values[1]
    } else {
        speed1
    };
    w_u8(&mut b, speed1);
    w_u8(&mut b, speed2);
    w_u8(&mut b, s.arp_len);
    w_f32(&mut b, s.hz);
    w_i16(&mut b, s.pattern_length as i16);
    w_i16(&mut b, s.orders_length as i16);
    w_u8(&mut b, s.highlight_a);
    w_u8(&mut b, s.highlight_b);
    if version >= 96 {
        w_i16(&mut b, s.virtual_tempo_numerator as i16);
        w_i16(&mut b, s.virtual_tempo_denominator as i16);
    } else {
        w_u32(&mut b, 0);
    }
    w_str(&mut b, &s.name);
    w_str(&mut b, &s.notes);
    b
}

fn encode_adir_block(dirs: &[AssetDir]) -> Vec<u8> {
    let mut b = Vec::new();
    // "ADIR" (one-byte entries) is accepted by Furnace 0.6.8.x and newer.
    b.extend_from_slice(b"ADIR");
    w_u32(&mut b, 0);
    w_u32(&mut b, dirs.len() as u32);
    for d in dirs {
        w_str(&mut b, &d.name);
        w_u16(&mut b, d.entries.len() as u16);
        for &e in &d.entries {
            w_u8(&mut b, e.min(255) as u8);
        }
    }
    b
}

fn encode_flag_block(f: &ChipFlags) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"FLAG");
    w_u32(&mut b, 0);
    let mut keys: Vec<&String> = f.config.keys().collect();
    keys.sort();
    let mut config = String::new();
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            config.push('\n');
        }
        config.push_str(k);
        config.push('=');
        config.push_str(&f.config[*k]);
    }
    w_str(&mut b, &config);
    b
}

fn encode_wave_block(w: &Wavetable) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"WAVE");
    w_u32(&mut b, 0);
    w_str(&mut b, &w.name);
    w_i32(&mut b, w.len as i32);
    w_i32(&mut b, w.min);
    w_i32(&mut b, w.max);
    for i in 0..w.len {
        let v = w.data.get(i as usize).copied().unwrap_or(0);
        w_u32(&mut b, v);
    }
    b
}

fn encode_sample_block(s: &Sample) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"SMP2");
    w_u32(&mut b, 0);
    w_str(&mut b, &s.name);
    w_i32(&mut b, s.samples);
    w_i32(&mut b, s.center_rate);
    w_i32(&mut b, s.legacy_rate);
    w_u8(&mut b, s.depth);
    w_u8(&mut b, s.loop_mode);
    w_u8(&mut b, s.brr_emphasis);
    w_u8(&mut b, s.flags);
    w_i32(&mut b, s.loop_start);
    w_i32(&mut b, s.loop_end);
    // render_on: 4 sample types * 32 chips
    for t in 0..4 {
        let mut mask = 0u32;
        for c in 0..32 {
            if s.render_on[t * 32 + c] {
                mask |= 1 << c;
            }
        }
        w_u32(&mut b, mask);
    }
    // PCM data
    let need = if s.depth == 8 {
        (s.samples.max(0) as usize).saturating_mul(1)
    } else if s.depth == 16 {
        (s.samples.max(0) as usize).saturating_mul(2)
    } else {
        s.data.len()
    };
    for i in 0..need {
        w_u8(&mut b, s.data.get(i).copied().unwrap_or(0));
    }
    b
}

fn encode_pattern_block(p: &Pattern, _version: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"PATN");
    w_u32(&mut b, 0);
    w_u8(&mut b, p.subsong);
    w_u8(&mut b, p.channel);
    w_i16(&mut b, p.index as i16);
    w_str(&mut b, &p.name);

    let mut empty_rows = 0usize;
    for row in &p.rows {
        let cell = row.first();
        let mut mask = 0u8;
        let mut effect_mask = 0u16;

        if let Some(c) = cell {
            if c.note >= 0 {
                mask |= 1;
            }
            if c.instrument >= 0 {
                mask |= 2;
            }
            if c.volume >= 0 {
                mask |= 4;
            }
            for (i, &(fx, _val)) in c.effects.iter().enumerate().take(8) {
                if fx == 0xff {
                    continue;
                }
                if i == 0 {
                    // First effect uses the two direct mask bits.
                    mask |= 8 | 16;
                    effect_mask |= 1;
                } else if i < 4 {
                    mask |= 32;
                    effect_mask |= 1 << (i * 2);
                } else {
                    mask |= 64;
                    effect_mask |= 1 << (i * 2);
                }
                effect_mask |= 2 << (i * 2);
            }
        }

        if mask == 0 {
            empty_rows += 1;
            if empty_rows > 127 {
                w_u8(&mut b, 128 | (empty_rows as u8 - 2));
                empty_rows = 0;
            }
            continue;
        }

        if empty_rows > 1 {
            w_u8(&mut b, 128 | (empty_rows as u8 - 2));
            empty_rows = 0;
        } else if empty_rows == 1 {
            w_u8(&mut b, 0);
            empty_rows = 0;
        }

        w_u8(&mut b, mask);
        if mask & 32 != 0 {
            w_u8(&mut b, (effect_mask & 0xff) as u8);
        }
        if mask & 64 != 0 {
            w_u8(&mut b, ((effect_mask >> 8) & 0xff) as u8);
        }
        if let Some(c) = cell {
            if mask & 1 != 0 {
                w_u8(&mut b, c.note.clamp(0, 180) as u8);
            }
            if mask & 2 != 0 {
                w_u8(&mut b, c.instrument.clamp(0, 255) as u8);
            }
            if mask & 4 != 0 {
                w_u8(&mut b, c.volume.clamp(0, 255) as u8);
            }
            for i in 0..8 {
                if effect_mask & (1 << (i * 2)) != 0 {
                    let fx = c.effects.get(i).map(|p| p.0).unwrap_or(0);
                    w_u8(&mut b, fx);
                }
                if effect_mask & (2 << (i * 2)) != 0 {
                    let val = c.effects.get(i).map(|p| p.1).unwrap_or(0);
                    w_u8(&mut b, val);
                }
            }
        }
    }
    w_u8(&mut b, 0xff);
    b
}

fn encode_instrument_block(ins: &Instrument, song_version: u16) -> Vec<u8> {
    let (magic, payload) = match ins.format {
        InstrumentFormat::Legacy => (b"INST", encode_legacy_payload(ins, song_version)),
        InstrumentFormat::FeatureBased => (b"INS2", encode_feature_payload(ins, song_version)),
    };
    let mut b = Vec::new();
    b.extend_from_slice(magic);
    w_u32(&mut b, payload.len() as u32);
    b.extend_from_slice(&payload);
    b
}

/// Serializes a parsed [`Instrument`] into a standalone `.fui` file.
pub fn write_fui(ins: &Instrument) -> Vec<u8> {
    match ins.format {
        InstrumentFormat::FeatureBased => {
            let version = ins.embedded_version.unwrap_or(ins.format_version);
            let payload = encode_feature_payload(ins, version);
            let mut b = Vec::new();
            b.extend_from_slice(b"FINS");
            b.extend_from_slice(&payload);
            b
        }
        InstrumentFormat::Legacy => {
            let version = ins.format_version;
            let payload = encode_legacy_payload(ins, version);
            let mut b = Vec::new();
            b.extend_from_slice(FUI_MAGIC);
            w_u16(&mut b, version);
            w_u16(&mut b, 0);
            w_u32(&mut b, 24);
            b.extend_from_slice(b"INST");
            w_u32(&mut b, payload.len() as u32);
            b.extend_from_slice(&payload);
            b
        }
    }
}

// ---------------------------------------------------------------------------
// Reverse conversions (parser-side legacy fixups are applied on load)

fn ws_bounds(ws: MacroWordSize) -> (i64, i64) {
    match ws {
        MacroWordSize::Unsigned8 => (0, 255),
        MacroWordSize::Signed8 => (-128, 127),
        MacroWordSize::Signed16 => (-32768, 32767),
        MacroWordSize::Signed32 => (i32::MIN as i64, i32::MAX as i64),
    }
}

fn solve_scaled(target: i64, factor: i64, offset: i64, bounds: (i64, i64)) -> i64 {
    if factor == 0 {
        return 0i64.clamp(bounds.0, bounds.1);
    }
    let rhs = target - offset;
    let approx = ((rhs as f64 * 255.0) / factor as f64).round() as i64;
    for delta in -8i64..=8 {
        let p = approx + delta;
        if p >= bounds.0 && p <= bounds.1 && offset + (factor * p) / 255 == target {
            return p;
        }
    }
    let span = bounds.1 - bounds.0;
    if span <= 70_000 {
        for p in bounds.0..=bounds.1 {
            if offset + (factor * p) / 255 == target {
                return p;
            }
        }
    } else {
        for delta in -4096i64..=4096 {
            let p = approx + delta;
            if p >= bounds.0 && p <= bounds.1 && offset + (factor * p) / 255 == target {
                return p;
            }
        }
    }
    target.clamp(bounds.0, bounds.1)
}

fn solve_shift(target: i64, factor: i64, shift: u32, bounds: (i64, i64)) -> i64 {
    if factor == 0 {
        return 0;
    }
    let approx = ((target as f64 * (1u32 << shift) as f64) / factor as f64).round() as i64;
    for delta in -8i64..=8 {
        let p = approx + delta;
        if p >= bounds.0 && p <= bounds.1 && ((factor * p) >> shift) == target {
            return p;
        }
    }
    let span = bounds.1 - bounds.0;
    if span <= 70_000 {
        for p in bounds.0..=bounds.1 {
            if ((factor * p) >> shift) == target {
                return p;
            }
        }
    } else {
        for delta in -4096i64..=4096 {
            let p = approx + delta;
            if p >= bounds.0 && p <= bounds.1 && ((factor * p) >> shift) == target {
                return p;
            }
        }
    }
    target.clamp(bounds.0, bounds.1)
}

fn solve_val0(target0: i64, top: i64, bounds: (i64, i64)) -> i64 {
    if target0 < top {
        return target0;
    }
    let td = target0 - top;
    let approx = (td * 256 / 255).max(0);
    for delta in -8i64..=8 {
        let d = (approx + delta).max(0);
        let p = top + d;
        if p >= bounds.0 && p <= bounds.1 && ((255 + d * 255) >> 8) == td {
            return p;
        }
    }
    for d in 0i64..=4096 {
        let p = top + d;
        if p > bounds.1 {
            break;
        }
        if ((255 + d * 255) >> 8) == td {
            return p;
        }
    }
    target0.clamp(bounds.0, bounds.1)
}

fn inverse_macro_adsr(m: &mut Macro) {
    if m.open & 2 == 0 && m.open & 4 == 0 {
        return;
    }
    let orig_len = m.values.len();
    if orig_len == 0 {
        return;
    }
    let bounds = ws_bounds(m.word_size);
    let n = orig_len.max(13);
    let mut work = vec![0i32; n];
    work[..orig_len].copy_from_slice(&m.values);
    let top = work[1] as i64;
    let pre0 = solve_val0(work[0] as i64, top, bounds);
    work[0] = pre0 as i32;
    let bottom = work[0] as i64;
    let top = work[1] as i64;
    let actual_range = (top - bottom).abs();
    let range = actual_range << 8;
    if m.open & 2 != 0 {
        for idx in [2usize, 4, 7, 8] {
            let t = work[idx] as i64;
            let pre = if range == 0 {
                0
            } else {
                solve_scaled(t, range, 0, bounds)
            };
            work[idx] = pre as i32;
        }
        let t5 = work[5] as i64;
        let delta = top - bottom;
        let pre5 = if delta == 0 {
            0
        } else {
            solve_scaled(t5, delta, bottom, bounds)
        };
        work[5] = pre5 as i32;
    } else if m.open & 4 != 0 {
        let mode = work[12] & 3;
        let t = work[11] as i64;
        let pre = match mode {
            0 => solve_shift(t, actual_range, 1, bounds),
            1 => solve_shift(t, actual_range, 2, bounds),
            2 => {
                let p = (t as u32 >> 6) as i64;
                p.clamp(bounds.0, bounds.1)
            }
            _ => t,
        };
        work[11] = pre as i32;
    }
    m.values.copy_from_slice(&work[..orig_len]);
}

fn inverse_tl_macro(m: &mut Macro) {
    let count = if m.open & 6 != 0 {
        2.min(m.values.len())
    } else {
        m.values.len()
    };
    for v in &mut m.values[..count] {
        *v ^= 0x7f;
    }
}

fn inverse_c64_cutoff_macro(ins: &mut Instrument) {
    let target_alg = ins.standard.macros[MACRO_ALG].clone();
    let mut pre_vol = target_alg;
    pre_vol.code = MACRO_VOL as u8;
    if !ins.c64.filter_macro_absolute {
        pre_vol.values = pre_vol.values.iter().map(|v| v.wrapping_neg()).collect();
    }
    ins.standard.macros[MACRO_VOL] = pre_vol;
    ins.standard.macros[MACRO_ALG] = Macro::new(MACRO_ALG as u8);
}

fn inverse_c64_special_macro(ins: &mut Instrument) {
    let target_ex4 = ins.standard.macros[MACRO_EX4].clone();
    if target_ex4.open & 6 != 0 {
        return;
    }
    let max_len = target_ex4.values.len();
    let mut pre_ex4 = target_ex4.clone();
    pre_ex4.values = target_ex4
        .values
        .iter()
        .map(|v| if v & 8 != 0 { 1 } else { 0 })
        .collect();
    let mut pre_ex3 = Macro::new(MACRO_EX3 as u8);
    pre_ex3.open = 0;
    pre_ex3.values = target_ex4.values.iter().map(|v| (v & 6) >> 1).collect();
    let _ = max_len;
    ins.standard.macros[MACRO_EX3] = pre_ex3;
    ins.standard.macros[MACRO_EX4] = pre_ex4;
}

fn inverse_c64_macros(ins: &mut Instrument, version: u16) {
    if ins.kind != 3 || version >= 187 {
        return;
    }
    inverse_c64_special_macro(ins);
    if ins.c64.volume_macro_is_cutoff {
        inverse_c64_cutoff_macro(ins);
    }
}

fn inverse_adsr_all(ins: &mut Instrument) {
    for m in &mut ins.standard.macros {
        inverse_macro_adsr(m);
    }
    for op in &mut ins.operator_macros {
        for m in &mut op.macros {
            inverse_macro_adsr(m);
        }
    }
}

fn pre_legacy(ins: &Instrument, version: u16) -> Instrument {
    let mut pre = ins.clone();
    // Reverse of parse_legacy_instrument conversions (last to first).
    if version < 245 {
        inverse_adsr_all(&mut pre);
    }
    if version < 250 && (pre.kind == 33 || pre.kind == 19) {
        // parser zeroes ksr; writing zero reproduces it
    }
    inverse_c64_macros(&mut pre, version);

    if version < 167 {
        for op in &mut pre.operator_macros {
            inverse_tl_macro(&mut op.macros[OP_MACRO_TL]);
        }
    }

    if version < 31 {
        let arp = &mut pre.standard.macros[MACRO_ARP];
        for v in &mut arp.values {
            *v = v.wrapping_add(12);
        }
        arp.mode = 0;
    }

    if version < 193 && (pre.kind == 6 || pre.kind == 7) {
        for v in &mut pre.standard.macros[MACRO_WAVE].values {
            *v -= 1;
        }
    }
    if version < 87 && pre.kind == 3 {
        if pre.c64.volume_macro_is_cutoff && !pre.c64.filter_macro_absolute {
            for v in &mut pre.standard.macros[MACRO_VOL].values {
                *v = v.wrapping_add(18);
            }
        }
        if !pre.c64.duty_macro_absolute {
            for v in &mut pre.standard.macros[MACRO_DUTY].values {
                *v = v.wrapping_add(12);
            }
        }
    }
    pre
}

fn pre_feature(ins: &Instrument, version: u16) -> Instrument {
    let mut pre = ins.clone();
    if version < 245 {
        inverse_adsr_all(&mut pre);
    }
    inverse_c64_macros(&mut pre, version);
    if version < 167 {
        for op in &mut pre.operator_macros {
            inverse_tl_macro(&mut op.macros[OP_MACRO_TL]);
        }
    }
    if version < 193 && (pre.kind == 6 || pre.kind == 7) {
        for v in &mut pre.standard.macros[MACRO_WAVE].values {
            *v -= 1;
        }
    }
    pre
}

// ---------------------------------------------------------------------------
// Legacy instrument payload (INST block)

fn encode_legacy_payload(ins: &Instrument, version: u16) -> Vec<u8> {
    let pre = pre_legacy(ins, version);
    let mut b = Vec::new();
    w_u16(&mut b, pre.embedded_version.unwrap_or(version));
    w_u8(&mut b, pre.kind as u8);
    w_u8(&mut b, 0);
    w_str(&mut b, &pre.name);

    // FM base
    let fms_header = if version >= 77 && pre.fm.opz_fms2.is_some() {
        if pre.fm.fms_lfo { 0 } else { pre.fm.fms }
    } else {
        pre.fm.fms
    };
    let ams_header = if version >= 77 && pre.fm.opz_ams2.is_some() {
        if pre.fm.ams_lfo { 0 } else { pre.fm.ams }
    } else {
        pre.fm.ams
    };
    w_u8(&mut b, pre.fm.algorithm);
    w_u8(&mut b, pre.fm.feedback);
    w_u8(&mut b, fms_header);
    w_u8(&mut b, ams_header);
    w_u8(&mut b, pre.fm.operator_count);
    w_u8(&mut b, pre.fm.opll_preset);
    w_u8(&mut b, 0);
    w_u8(&mut b, 0);

    for op in &pre.operators {
        w_u8(&mut b, op.am);
        w_u8(&mut b, op.ar);
        w_u8(&mut b, op.dr);
        w_u8(&mut b, op.mult);
        w_u8(&mut b, op.rr);
        w_u8(&mut b, op.sl);
        w_u8(&mut b, op.tl);
        w_u8(&mut b, op.dt2);
        w_u8(&mut b, op.rs);
        w_u8(&mut b, op.dt);
        w_u8(&mut b, op.d2r);
        w_u8(&mut b, op.ssg_env);
        w_u8(&mut b, op.dam);
        w_u8(&mut b, op.dvb);
        w_u8(&mut b, op.egt);
        w_u8(&mut b, op.ksl);
        w_u8(&mut b, op.sus);
        w_u8(&mut b, op.vib);
        w_u8(&mut b, op.ws);
        w_u8(&mut b, op.ksr);
        w_bool(&mut b, op.enabled);
        w_u8(&mut b, op.kvs_mode);
        b.extend_from_slice(&[0u8; 10]);
    }

    // Game Boy
    w_u8(&mut b, pre.game_boy.volume);
    w_u8(&mut b, pre.game_boy.direction);
    w_u8(&mut b, pre.game_boy.length);
    w_u8(
        &mut b,
        if pre.game_boy.sound_length_infinite {
            255
        } else {
            pre.game_boy.sound_length
        },
    );

    // C64
    w_bool(&mut b, pre.c64.triangle);
    w_bool(&mut b, pre.c64.saw);
    w_bool(&mut b, pre.c64.pulse);
    w_bool(&mut b, pre.c64.noise);
    w_u8(&mut b, pre.c64.attack);
    w_u8(&mut b, pre.c64.decay);
    w_u8(&mut b, pre.c64.sustain);
    w_u8(&mut b, pre.c64.release);
    w_u16(&mut b, pre.c64.duty);
    w_bool(&mut b, pre.c64.ring_mod);
    w_bool(&mut b, pre.c64.osc_sync);
    w_bool(&mut b, pre.c64.to_filter);
    w_bool(&mut b, pre.c64.init_filter);
    w_bool(&mut b, pre.c64.volume_macro_is_cutoff);
    w_u8(&mut b, pre.c64.resonance);
    w_bool(&mut b, pre.c64.low_pass);
    w_bool(&mut b, pre.c64.band_pass);
    w_bool(&mut b, pre.c64.high_pass);
    w_bool(&mut b, pre.c64.channel3_off);
    w_u16(&mut b, pre.c64.cutoff);
    w_bool(&mut b, pre.c64.duty_macro_absolute);
    w_bool(&mut b, pre.c64.filter_macro_absolute);

    // Amiga
    w_i16(&mut b, pre.amiga.initial_sample);
    w_u8(&mut b, pre.amiga.mode);
    w_u8(&mut b, pre.amiga.wavetable_length);
    b.extend_from_slice(&[0u8; 12]);

    let sm = &pre.standard.macros;
    let om = &pre.operator_macros;

    for code in 0..4 {
        w_i32(&mut b, sm[code].values.len() as i32);
    }
    if version >= 17 {
        for code in 4..8 {
            w_i32(&mut b, sm[code].values.len() as i32);
        }
    }
    for code in 0..4 {
        w_i32(&mut b, sm[code].loop_point);
    }
    if version >= 17 {
        for code in 4..8 {
            w_i32(&mut b, sm[code].loop_point);
        }
    }
    w_u8(&mut b, sm[MACRO_ARP].mode);
    w_u8(&mut b, 0); // old volume height
    w_u8(&mut b, 0); // old duty height
    w_u8(&mut b, 0); // old wave height
    for code in 0..4 {
        for &v in &sm[code].values {
            w_i32(&mut b, v);
        }
    }
    if version >= 17 {
        for code in 4..8 {
            for &v in &sm[code].values {
                w_i32(&mut b, v);
            }
        }
    }

    if version >= 29 {
        for code in 8..12 {
            w_i32(&mut b, sm[code].values.len() as i32);
        }
        for code in 8..12 {
            w_i32(&mut b, sm[code].loop_point);
        }
        for code in 0..12 {
            w_u8(&mut b, sm[code].open);
        }
        for code in 8..12 {
            for &v in &sm[code].values {
                w_i32(&mut b, v);
            }
        }
        for op in 0..4 {
            for code in 0..12 {
                w_i32(&mut b, om[op].macros[code].values.len() as i32);
            }
            for code in 0..12 {
                w_i32(&mut b, om[op].macros[code].loop_point);
            }
            for code in 0..12 {
                w_u8(&mut b, om[op].macros[code].open);
            }
        }
        for op in 0..4 {
            for code in 0..12 {
                for &v in &om[op].macros[code].values {
                    w_u8(&mut b, v as u8);
                }
            }
        }
    }
    if version >= 44 {
        for code in 0..12 {
            w_i32(&mut b, sm[code].release_point);
        }
        for op in 0..4 {
            for code in 0..12 {
                w_i32(&mut b, om[op].macros[code].release_point);
            }
        }
    }
    if version >= 61 {
        for op in 0..4 {
            for code in 12..20 {
                w_i32(&mut b, om[op].macros[code].values.len() as i32);
            }
            for code in 12..20 {
                w_i32(&mut b, om[op].macros[code].loop_point);
            }
            for code in 12..20 {
                w_i32(&mut b, om[op].macros[code].release_point);
            }
            for code in 12..20 {
                w_u8(&mut b, om[op].macros[code].open);
            }
        }
        for op in 0..4 {
            for code in 12..20 {
                for &v in &om[op].macros[code].values {
                    w_u8(&mut b, v as u8);
                }
            }
        }
    }

    if version >= 63 {
        w_bool(&mut b, pre.fm.fixed_drums);
        w_u8(&mut b, 0);
        w_u16(&mut b, pre.fm.kick_freq);
        w_u16(&mut b, pre.fm.snare_hat_freq);
        w_u16(&mut b, pre.fm.tom_top_freq);
    }
    if version >= 67 {
        w_bool(&mut b, pre.amiga.use_note_map);
        if pre.amiga.use_note_map {
            for note in 60..180 {
                let v = pre.amiga.note_map.get(note).map(|e| e.note).unwrap_or(0);
                w_i32(&mut b, v);
            }
            for note in 60..180 {
                let v = pre.amiga.note_map.get(note).map(|e| e.sample).unwrap_or(0);
                w_i16(&mut b, v);
            }
        }
    }
    if version >= 73 {
        w_u32(&mut b, pre.namco163.wave);
        w_u8(&mut b, pre.namco163.wave_position);
        w_u8(&mut b, pre.namco163.wave_length);
        w_u8(&mut b, pre.namco163.wave_mode);
        w_u8(&mut b, 0);
    }
    if version >= 76 {
        for code in 12..20 {
            w_i32(&mut b, sm[code].values.len() as i32);
        }
        for code in 12..20 {
            w_i32(&mut b, sm[code].loop_point);
        }
        for code in 12..20 {
            w_i32(&mut b, sm[code].release_point);
        }
        for code in 12..20 {
            w_u8(&mut b, sm[code].open);
        }
        for code in 12..20 {
            for &v in &sm[code].values {
                w_i32(&mut b, v);
            }
        }
        w_u32(&mut b, pre.fds.modulation_speed);
        w_u32(&mut b, pre.fds.modulation_depth);
        w_bool(&mut b, pre.fds.init_mod_table_with_first_wave);
        b.extend_from_slice(&[0u8; 3]);
        b.extend_from_slice(&pre.fds.modulation_table);
    }
    if version >= 77 {
        w_u8(&mut b, pre.fm.opz_fms2.unwrap_or(fms_header));
        w_u8(&mut b, pre.fm.opz_ams2.unwrap_or(ams_header));
    }
    if version >= 79 {
        w_u32(&mut b, pre.wave_synth.first_wave);
        w_u32(&mut b, pre.wave_synth.second_wave);
        w_u8(&mut b, pre.wave_synth.rate_divider);
        w_u8(&mut b, pre.wave_synth.effect);
        w_bool(&mut b, pre.wave_synth.enabled);
        w_bool(&mut b, pre.wave_synth.global);
        w_u8(&mut b, pre.wave_synth.speed);
        w_u8(&mut b, pre.wave_synth.param1);
        w_u8(&mut b, pre.wave_synth.param2);
        w_u8(&mut b, pre.wave_synth.param3);
        w_u8(&mut b, pre.wave_synth.param4);
    }
    if version >= 84 {
        let order = [
            MACRO_VOL,
            MACRO_DUTY,
            MACRO_WAVE,
            MACRO_PITCH,
            MACRO_EX1,
            MACRO_EX2,
            MACRO_EX3,
            MACRO_ALG,
            MACRO_FB,
            MACRO_FMS,
            MACRO_AMS,
            MACRO_PAN_L,
            MACRO_PAN_R,
            MACRO_PHASE_RESET,
            MACRO_EX4,
            MACRO_EX5,
            MACRO_EX6,
            MACRO_EX7,
            MACRO_EX8,
        ];
        for code in order {
            w_u8(&mut b, sm[code].mode);
        }
    }
    if version >= 89 {
        w_bool(&mut b, pre.c64.no_test);
    }
    if version >= 93 {
        w_u8(&mut b, pre.multipcm.attack_rate);
        w_u8(&mut b, pre.multipcm.decay1_rate);
        w_u8(&mut b, pre.multipcm.decay_level);
        w_u8(&mut b, pre.multipcm.decay2_rate);
        w_u8(&mut b, pre.multipcm.release_rate);
        w_u8(&mut b, pre.multipcm.rate_correction);
        w_u8(&mut b, pre.multipcm.lfo_rate);
        w_u8(&mut b, pre.multipcm.vibrato_depth);
        w_u8(&mut b, pre.multipcm.am_depth);
        b.extend_from_slice(&[0u8; 23]);
    }
    if version >= 104 {
        w_bool(&mut b, pre.sound_unit.use_sample);
        w_bool(&mut b, pre.sound_unit.switch_roles);
    }
    if version >= 105 {
        w_u8(&mut b, pre.game_boy.hardware_sequence.len() as u8);
        for e in &pre.game_boy.hardware_sequence {
            w_u8(&mut b, e.command);
            w_u16(&mut b, e.data);
        }
    }
    if version >= 106 {
        w_bool(&mut b, pre.game_boy.software_envelope);
        w_bool(&mut b, pre.game_boy.always_init_envelope);
    }
    if version >= 107 {
        w_u8(&mut b, pre.es5506.filter_mode);
        w_u16(&mut b, pre.es5506.k1);
        w_u16(&mut b, pre.es5506.k2);
        w_u16(&mut b, pre.es5506.envelope_count);
        w_u8(&mut b, pre.es5506.left_volume_ramp);
        w_u8(&mut b, pre.es5506.right_volume_ramp);
        w_u8(&mut b, pre.es5506.k1_ramp);
        w_u8(&mut b, pre.es5506.k2_ramp);
        w_u8(&mut b, pre.es5506.k1_slow);
        w_u8(&mut b, pre.es5506.k2_slow);
    }
    if version >= 109 {
        w_bool(&mut b, pre.snes.use_envelope);
        if version < 118 {
            w_u8(&mut b, 0);
            w_u8(&mut b, 0);
        } else {
            w_u8(&mut b, pre.snes.gain_mode);
            w_u8(&mut b, pre.snes.gain);
        }
        w_u8(&mut b, pre.snes.attack);
        w_u8(&mut b, pre.snes.decay);
        let sr = (pre.snes.sustain & 7) | if pre.snes.sustain_mode != 0 { 8 } else { 0 };
        w_u8(&mut b, sr);
        w_u8(&mut b, pre.snes.release);
    }
    if version >= 111 {
        for code in 0..20 {
            w_u8(&mut b, sm[code].speed);
        }
        for code in 0..20 {
            w_u8(&mut b, sm[code].delay);
        }
        for op in 0..4 {
            for code in 0..20 {
                w_u8(&mut b, om[op].macros[code].speed);
            }
            for code in 0..20 {
                w_u8(&mut b, om[op].macros[code].delay);
            }
        }
    }
    b
}

// ---------------------------------------------------------------------------
// Feature-based instrument payload (INS2 / FINS)

fn push_feature(b: &mut Vec<u8>, code: &[u8; 2], data: &[u8]) {
    b.extend_from_slice(code);
    w_u16(b, data.len() as u16);
    b.extend_from_slice(data);
}

fn encode_macro_table(macros: &[Macro], operator: bool) -> Vec<u8> {
    let mut b = Vec::new();
    w_u16(&mut b, 8);
    for (code, m) in macros.iter().enumerate() {
        w_u8(&mut b, code as u8);
        w_u8(&mut b, m.values.len() as u8);
        w_u8(&mut b, m.loop_point as u8);
        w_u8(&mut b, m.release_point as u8);
        w_u8(&mut b, m.mode);
        let word_bits = match m.word_size {
            MacroWordSize::Unsigned8 => 0u8,
            MacroWordSize::Signed8 => 1,
            MacroWordSize::Signed16 => 2,
            MacroWordSize::Signed32 => 3,
        };
        let mask = if operator { 7 } else { 0x0f };
        w_u8(&mut b, (word_bits << 6) | (m.open & mask));
        w_u8(&mut b, m.delay);
        w_u8(&mut b, m.speed);
        for &v in &m.values {
            match m.word_size {
                MacroWordSize::Unsigned8 => w_u8(&mut b, v as u8),
                MacroWordSize::Signed8 => w_i8(&mut b, v as i8),
                MacroWordSize::Signed16 => w_i16(&mut b, v as i16),
                MacroWordSize::Signed32 => w_i32(&mut b, v),
            }
        }
    }
    w_u8(&mut b, 255);
    b
}

fn encode_feature_payload(ins: &Instrument, version: u16) -> Vec<u8> {
    let pre = pre_feature(ins, version);
    let mut b = Vec::new();
    w_u16(&mut b, pre.embedded_version.unwrap_or(version));
    w_u16(&mut b, pre.kind);

    let mut d = Vec::new();
    w_str(&mut d, &pre.name);
    push_feature(&mut b, b"NA", &d);

    if pre.fm != FmData::default() || pre.operators.iter().any(|o| *o != FmOperator::default()) {
        let mut d = Vec::new();
        let op_count = pre.fm.operator_count;
        let mut flags = 4u8;
        for (i, op) in pre.operators.iter().enumerate() {
            if op.enabled {
                flags |= 0x10 << i;
            }
        }
        w_u8(&mut d, flags);
        w_u8(
            &mut d,
            ((pre.fm.algorithm & 7) << 4) | (pre.fm.feedback & 7),
        );
        let (fms2, fms_field, ams2, ams_field) = if version >= 251 {
            let fms2 = u8::from(pre.fm.trem_lfo);
            let ams2 = (u8::from(pre.fm.fms_lfo) << 1) | u8::from(pre.fm.ams_lfo);
            (fms2, pre.fm.fms, ams2, pre.fm.ams)
        } else {
            let fms2 = if pre.fm.fms_lfo { pre.fm.fms } else { 0 };
            let fms_field = if pre.fm.fms_lfo { 0 } else { pre.fm.fms };
            let ams2 = if pre.fm.ams_lfo { pre.fm.ams } else { 0 };
            let ams_field = if pre.fm.ams_lfo { 0 } else { pre.fm.ams };
            (fms2, fms_field, ams2, ams_field)
        };
        w_u8(
            &mut d,
            ((fms2 & 7) << 5) | ((ams_field & 3) << 3) | (fms_field & 7),
        );
        w_u8(
            &mut d,
            ((ams2 & 3) << 6) | if op_count == 4 { 0x20 } else { 0 } | (pre.fm.opll_preset & 0x1f),
        );
        if version >= 224 {
            w_u8(&mut d, pre.fm.block & 0x0f);
        }
        for op in pre.operators.iter() {
            w_u8(
                &mut d,
                ((op.ksr & 1) << 7) | ((op.dt & 7) << 4) | (op.mult & 15),
            );
            w_u8(&mut d, ((op.sus & 1) << 7) | (op.tl & 0x7f));
            w_u8(
                &mut d,
                ((op.rs & 3) << 6) | ((op.vib & 1) << 5) | (op.ar & 0x1f),
            );
            w_u8(
                &mut d,
                ((op.am & 1) << 7) | ((op.ksl & 3) << 5) | (op.dr & 0x1f),
            );
            w_u8(
                &mut d,
                ((op.egt & 1) << 7) | ((op.kvs_mode & 3) << 5) | (op.d2r & 0x1f),
            );
            w_u8(&mut d, ((op.sl & 15) << 4) | (op.rr & 15));
            w_u8(&mut d, ((op.dvb & 15) << 4) | (op.ssg_env & 15));
            w_u8(
                &mut d,
                ((op.dam & 7) << 5) | ((op.dt2 & 3) << 3) | (op.ws & 7),
            );
        }
        push_feature(&mut b, b"FM", &d);
    }

    push_feature(
        &mut b,
        b"MA",
        &encode_macro_table(&pre.standard.macros, false),
    );
    for (i, op) in pre.operator_macros.iter().enumerate() {
        let code = [b'O', b'1' + i as u8];
        push_feature(&mut b, &code, &encode_macro_table(&op.macros, true));
    }

    // C64
    let mut d = Vec::new();
    let c = &pre.c64;
    w_u8(
        &mut d,
        (u8::from(c.duty_macro_absolute) << 7)
            | (u8::from(c.init_filter) << 6)
            | (u8::from(c.volume_macro_is_cutoff) << 5)
            | (u8::from(c.to_filter) << 4)
            | (u8::from(c.noise) << 3)
            | (u8::from(c.pulse) << 2)
            | (u8::from(c.saw) << 1)
            | u8::from(c.triangle),
    );
    w_u8(
        &mut d,
        (u8::from(c.osc_sync) << 7)
            | (u8::from(c.ring_mod) << 6)
            | (u8::from(c.no_test) << 5)
            | (u8::from(c.filter_macro_absolute) << 4)
            | (u8::from(c.channel3_off) << 3)
            | (u8::from(c.band_pass) << 2)
            | (u8::from(c.high_pass) << 1)
            | u8::from(c.low_pass),
    );
    w_u8(&mut d, ((c.attack & 15) << 4) | (c.decay & 15));
    w_u8(&mut d, ((c.sustain & 15) << 4) | (c.release & 15));
    w_u16(&mut d, c.duty & 0x0fff);
    w_u16(
        &mut d,
        (c.cutoff & 0x0fff) | (((c.resonance & 0x0f) as u16) << 12),
    );
    if version >= 199 {
        let next = ((c.resonance >> 4) & 0x0f)
            | if version >= 222 && c.reset_duty {
                0x10
            } else {
                0
            };
        w_u8(&mut d, next);
    }
    push_feature(&mut b, b"64", &d);

    // Game Boy
    let mut d = Vec::new();
    let g = &pre.game_boy;
    w_u8(
        &mut d,
        ((g.length & 7) << 5) | (u8::from(g.direction != 0) << 4) | (g.volume & 15),
    );
    let sl = if version < 259 && g.sound_length_infinite {
        255
    } else {
        g.sound_length
    };
    w_u8(&mut d, sl);
    let mut flags = 0u8;
    if version >= 259 && g.sound_length_infinite {
        flags |= 8;
    }
    if version >= 196 && g.double_wave {
        flags |= 4;
    }
    if g.always_init_envelope {
        flags |= 2;
    }
    if g.software_envelope {
        flags |= 1;
    }
    w_u8(&mut d, flags);
    w_u8(&mut d, g.hardware_sequence.len() as u8);
    for e in &g.hardware_sequence {
        w_u8(&mut d, e.command);
        w_u16(&mut d, e.data);
    }
    push_feature(&mut b, b"GB", &d);

    // Sample / Amiga
    let mut d = Vec::new();
    let a = &pre.amiga;
    let sm_use_map = a.use_note_map
        && !(pre.nes_sample_map.use_note_map
            && a.note_map.iter().all(|e| e.note == 0 && e.sample == 0));
    w_i16(&mut d, a.initial_sample);
    w_u8(
        &mut d,
        (u8::from(a.use_wave) << 2) | (u8::from(a.use_sample) << 1) | u8::from(sm_use_map),
    );
    w_u8(&mut d, a.wave_length);
    if sm_use_map {
        if version >= 246 {
            for note in 0..180 {
                let e = a.note_map.get(note);
                w_i16(&mut d, e.map(|x| x.note as i16).unwrap_or(0));
                w_i16(&mut d, e.map(|x| x.sample).unwrap_or(0));
            }
        } else {
            for note in 60..180 {
                let e = a.note_map.get(note);
                let note_val = if version < 152 {
                    (note as i32 - 60) as i16
                } else {
                    (e.map(|x| x.note).unwrap_or(0) - 60) as i16
                };
                w_i16(&mut d, note_val);
                w_i16(&mut d, e.map(|x| x.sample).unwrap_or(0));
            }
        }
    }
    push_feature(&mut b, b"SM", &d);

    // OPL drums
    let mut d = Vec::new();
    w_bool(&mut d, pre.fm.fixed_drums);
    w_u16(&mut d, pre.fm.kick_freq);
    w_u16(&mut d, pre.fm.snare_hat_freq);
    w_u16(&mut d, pre.fm.tom_top_freq);
    push_feature(&mut b, b"LD", &d);

    // SNES
    let mut d = Vec::new();
    let s = &pre.snes;
    w_u8(&mut d, ((s.decay & 7) << 4) | (s.attack & 15));
    w_u8(&mut d, ((s.sustain & 7) << 5) | (s.release & 31));
    let mut b2 = (u8::from(s.use_envelope) << 4) | (s.gain_mode & 7);
    if version < 131 && s.sustain_mode != 0 {
        b2 |= 8;
    }
    w_u8(&mut d, b2);
    w_u8(&mut d, s.gain);
    if version >= 131 {
        w_u8(&mut d, ((s.sustain_mode & 3) << 5) | (s.decay2 & 31));
    }
    push_feature(&mut b, b"SN", &d);

    // Namco 163
    let mut d = Vec::new();
    let n = &pre.namco163;
    w_u32(&mut d, n.wave);
    w_u8(&mut d, n.wave_position);
    w_u8(&mut d, n.wave_length);
    w_u8(&mut d, n.wave_mode);
    if version >= 164 {
        w_bool(&mut d, n.per_channel_wave_position);
        if n.per_channel_wave_position {
            d.extend_from_slice(&n.channel_wave_positions);
            d.extend_from_slice(&n.channel_wave_lengths);
        }
    }
    push_feature(&mut b, b"N1", &d);

    // FDS
    let mut d = Vec::new();
    w_u32(&mut d, pre.fds.modulation_speed);
    w_u32(&mut d, pre.fds.modulation_depth);
    w_bool(&mut d, pre.fds.init_mod_table_with_first_wave);
    d.extend_from_slice(&pre.fds.modulation_table);
    push_feature(&mut b, b"FD", &d);

    // Wave synth
    let mut d = Vec::new();
    let ws = &pre.wave_synth;
    w_u32(&mut d, ws.first_wave);
    w_u32(&mut d, ws.second_wave);
    w_u8(&mut d, ws.rate_divider);
    w_u8(&mut d, ws.effect);
    w_bool(&mut d, ws.enabled);
    w_bool(&mut d, ws.global);
    w_u8(&mut d, ws.speed);
    w_u8(&mut d, ws.param1);
    w_u8(&mut d, ws.param2);
    w_u8(&mut d, ws.param3);
    w_u8(&mut d, ws.param4);
    push_feature(&mut b, b"WS", &d);

    if !pre.sample_refs.is_empty() {
        let mut d = Vec::new();
        w_u16(&mut d, pre.sample_refs.len() as u16);
        for r in &pre.sample_refs {
            w_u16(&mut d, r.index);
        }
        for r in &pre.sample_refs {
            w_u32(&mut d, r.pointer);
        }
        push_feature(&mut b, b"LS", &d);
    }
    if !pre.wavetable_refs.is_empty() {
        let mut d = Vec::new();
        w_u16(&mut d, pre.wavetable_refs.len() as u16);
        for r in &pre.wavetable_refs {
            w_u16(&mut d, r.index);
        }
        for r in &pre.wavetable_refs {
            w_u32(&mut d, r.pointer);
        }
        push_feature(&mut b, b"LW", &d);
    }

    // MultiPCM
    let mut d = Vec::new();
    let m = &pre.multipcm;
    w_u8(&mut d, m.attack_rate);
    w_u8(&mut d, m.decay1_rate);
    w_u8(&mut d, m.decay_level);
    w_u8(&mut d, m.decay2_rate);
    w_u8(&mut d, m.release_rate);
    w_u8(&mut d, m.rate_correction);
    w_u8(&mut d, m.lfo_rate);
    w_u8(&mut d, m.vibrato_depth);
    w_u8(&mut d, m.am_depth);
    if version >= 221 {
        w_u8(
            &mut d,
            u8::from(m.damp)
                | (u8::from(m.pseudo_reverb) << 1)
                | (u8::from(m.lfo_reset) << 2)
                | (u8::from(m.level_direct) << 3),
        );
    }
    push_feature(&mut b, b"MP", &d);

    // Sound Unit
    let mut d = Vec::new();
    w_bool(&mut d, pre.sound_unit.switch_roles);
    if version >= 185 {
        w_u8(&mut d, pre.sound_unit.hardware_sequence.len() as u8);
        for e in &pre.sound_unit.hardware_sequence {
            w_u8(&mut d, e.command);
            w_u8(&mut d, e.bound);
            w_u8(&mut d, e.value);
            w_u16(&mut d, e.speed);
        }
    }
    push_feature(&mut b, b"SU", &d);

    // ES5506
    let mut d = Vec::new();
    let e = &pre.es5506;
    w_u8(&mut d, e.filter_mode);
    w_u16(&mut d, e.k1);
    w_u16(&mut d, e.k2);
    w_u16(&mut d, e.envelope_count);
    w_u8(&mut d, e.left_volume_ramp);
    w_u8(&mut d, e.right_volume_ramp);
    w_u8(&mut d, e.k1_ramp);
    w_u8(&mut d, e.k2_ramp);
    w_u8(&mut d, e.k1_slow);
    w_u8(&mut d, e.k2_slow);
    push_feature(&mut b, b"ES", &d);

    // X1-010
    let mut d = Vec::new();
    w_u32(&mut d, pre.x1_010.bank_slot);
    push_feature(&mut b, b"X1", &d);

    // NES sample map
    if pre.nes_sample_map.use_note_map || !pre.nes_sample_map.entries.is_empty() {
        let mut d = Vec::new();
        let use_map = pre.nes_sample_map.use_note_map;
        w_bool(&mut d, use_map);
        if use_map {
            let start = if version >= 246 { 0 } else { 60 };
            for note in start..180u16 {
                let entry = pre.nes_sample_map.entries.iter().find(|e| e.note == note);
                w_u8(&mut d, entry.map(|e| e.pitch).unwrap_or(0));
                w_u8(&mut d, entry.map(|e| e.delta).unwrap_or(0));
            }
        }
        push_feature(&mut b, b"NE", &d);
    }

    // ESFM
    let mut d = Vec::new();
    w_u8(&mut d, pre.esfm.noise & 3);
    for op in &pre.esfm.operators {
        w_u8(
            &mut d,
            ((op.delay & 7) << 5)
                | ((op.output_level & 7) << 2)
                | (u8::from(op.right) << 1)
                | u8::from(op.left),
        );
        w_u8(&mut d, (op.mod_in & 7) | (u8::from(op.fixed) << 3));
        w_u8(&mut d, op.ct);
        w_u8(&mut d, op.dt);
    }
    push_feature(&mut b, b"EF", &d);

    // PowerNoise
    let mut d = Vec::new();
    w_u8(&mut d, pre.power_noise.octave);
    push_feature(&mut b, b"PN", &d);

    // SID2
    let mut d = Vec::new();
    w_u8(
        &mut d,
        (pre.sid2.volume & 0x0f)
            | ((pre.sid2.mix_mode & 3) << 4)
            | ((pre.sid2.noise_mode & 3) << 6),
    );
    push_feature(&mut b, b"S2", &d);

    // SID3
    if let Some(s3) = &pre.sid3 {
        let mut d = Vec::new();
        w_u8(
            &mut d,
            (u8::from(s3.duty_is_absolute) << 7)
                | (u8::from(s3.noise_on) << 3)
                | (u8::from(s3.pulse_on) << 2)
                | (u8::from(s3.saw_on) << 1)
                | u8::from(s3.triangle_on),
        );
        w_u8(&mut d, s3.attack);
        w_u8(&mut d, s3.decay);
        w_u8(&mut d, s3.sustain);
        w_u8(&mut d, s3.sustain_rate);
        w_u8(&mut d, s3.release);
        w_u8(&mut d, s3.mix_mode);
        w_u16(&mut d, s3.duty);
        w_u8(
            &mut d,
            (u8::from(s3.phase_modulation) << 7)
                | (u8::from(s3.special_wave_on) << 6)
                | (u8::from(s3.one_bit_noise) << 5)
                | (u8::from(s3.separate_noise_pitch) << 4)
                | (u8::from(s3.do_wavetable) << 3)
                | (u8::from(s3.reset_duty) << 2)
                | (u8::from(s3.osc_sync) << 1)
                | u8::from(s3.ring_mod),
        );
        w_u8(&mut d, s3.phase_mod_source);
        w_u8(&mut d, s3.ring_mod_source);
        w_u8(&mut d, s3.sync_source);
        w_u8(&mut d, s3.special_wave);
        w_u8(&mut d, s3.phase_inversion);
        w_u8(&mut d, s3.feedback);
        w_u8(&mut d, s3.filter_count);
        for f in s3.filters.iter().take(s3.filter_count.min(4) as usize) {
            w_u8(
                &mut d,
                (u8::from(f.enabled) << 7)
                    | (u8::from(f.init) << 6)
                    | (u8::from(f.absolute_cutoff) << 5)
                    | (u8::from(f.bind_cutoff_to_note) << 4)
                    | (u8::from(f.bind_cutoff_to_note_dir) << 3)
                    | (u8::from(f.bind_cutoff_on_note) << 2)
                    | (u8::from(f.bind_resonance_to_note) << 1)
                    | u8::from(f.bind_resonance_to_note_dir),
            );
            w_u8(&mut d, u8::from(f.bind_resonance_on_note) << 7);
            w_i16(&mut d, f.cutoff);
            w_u8(&mut d, f.resonance);
            w_u8(&mut d, f.output_volume);
            w_u8(&mut d, f.distortion_level);
            w_u8(&mut d, f.mode);
            w_u8(&mut d, f.filter_matrix);
            w_u8(&mut d, f.bind_cutoff_to_note_strength);
            w_u8(&mut d, f.bind_cutoff_to_note_center);
            w_u8(&mut d, f.bind_resonance_to_note_strength);
            w_u8(&mut d, f.bind_resonance_to_note_center);
        }
        push_feature(&mut b, b"S3", &d);
    }

    // Klattsch
    let mut d = Vec::new();
    let k = &pre.klattsch;
    w_u8(&mut d, k.transition);
    w_u8(&mut d, k.voicing);
    w_u8(&mut d, k.aspiration);
    w_u8(&mut d, k.tilt);
    w_u8(&mut d, k.effort);
    w_u8(&mut d, k.vibrato);
    w_u8(&mut d, k.tremolo);
    w_u8(&mut d, k.gain);
    w_u8(&mut d, k.bandwidth);
    w_u8(&mut d, k.formant_shift);
    push_feature(&mut b, b"KT", &d);

    for uf in &pre.unknown_features {
        push_feature(&mut b, &uf.code, &uf.data);
    }
    b.extend_from_slice(b"EN");
    b
}
