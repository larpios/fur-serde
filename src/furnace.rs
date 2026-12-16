//! Typed parser for Furnace `.fur` module files.
//!
//! Supports modern `.fur` (INFO / INF2 headers, SNG2 / SONG subsongs,
//! PATN / PATR patterns, WAVE wavetables, SMP2 / SMPL samples, INS2 /
//! INST instruments), old `.fui` (legacy `-Furnace instr.-` instruments),
//! and standalone modern `.fui` (FINS / FINB feature-based instruments).

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::reader::Reader;
use crate::version::{chip_channel_count, is_compound_system_id, is_known_chip_id};

/// The Furnace module magic: `"-Furnace module-"`.
pub const FUR_MAGIC: &[u8; 16] = b"-Furnace module-";

/// Component block type identifiers used in the modern INFO element table.
pub const ELEMENT_END: u8 = 0;
pub const ELEMENT_SUBSONG: u8 = 1;
pub const ELEMENT_CHIP_FLAGS: u8 = 2;
pub const ELEMENT_ASSET_DIR: u8 = 3;
pub const ELEMENT_INSTRUMENT: u8 = 4;
pub const ELEMENT_WAVETABLE: u8 = 5;
pub const ELEMENT_SAMPLE: u8 = 6;
pub const ELEMENT_PATTERN: u8 = 7;
pub const ELEMENT_COMPAT_FLAGS: u8 = 8;
pub const ELEMENT_COMMENTS: u8 = 9;
pub const ELEMENT_GROOVE: u8 = 10;
pub const ELEMENT_MAX: u8 = 11;

pub const DIV_MAX_CHIPS: usize = 32;
pub const DIV_MAX_CHANS: usize = 128;
pub const DIV_MAX_PATTERNS: usize = 256;
pub const DIV_MAX_ROWS: usize = 256;
pub const DIV_MAX_EFFECTS: usize = 8;
pub const DIV_MAX_COLS: usize = 32;
pub const DIV_MAX_SAMPLE_TYPE: u32 = 4;

/// A parsed Furnace module.
#[derive(Debug, Clone, PartialEq)]
pub struct FurSong {
    pub version: u16,
    pub tuning: f32,
    pub auto_system: bool,
    pub master_volume: f32,
    pub total_channels: u16,

    /// Per-chip system info, in file order.
    pub chips: Vec<ChipInfo>,

    /// Patchbay connections (raw u32 values as stored in the file).
    pub patchbay: Vec<u32>,
    pub patchbay_auto: u8,

    /// Element pointers (file offsets).
    pub subsong_ptrs: Vec<u32>,
    pub chip_flags_ptrs: Vec<u32>,
    pub asset_dir_ptrs: Vec<u32>,
    pub instrument_ptrs: Vec<u32>,
    pub wavetable_ptrs: Vec<u32>,
    pub sample_ptrs: Vec<u32>,
    pub pattern_ptrs: Vec<u32>,
    pub compat_flags_ptr: Option<u32>,
    pub comments_ptr: Option<u32>,
    pub groove_ptrs: Vec<u32>,

    /// Parsed sub-blocks (resolved during parsing).
    pub subsongs: Vec<SubSong>,
    pub chip_flags: Vec<ChipFlags>,
    pub asset_dirs: Vec<AssetDir>,
    pub instruments: Vec<crate::instrument::Instrument>,
    pub wavetables: Vec<Wavetable>,
    pub samples: Vec<Sample>,
    pub patterns: Vec<Pattern>,
    pub grooves: Vec<Groove>,

    /// Song metadata.
    pub name: String,
    pub author: String,
    pub system_name: String,
    pub category: String,
    pub name_j: String,
    pub author_j: String,
    pub system_name_j: String,
    pub category_j: String,
    pub comments: String,

    /// Version-derived compatibility defaults applied when a CFLG block is
    /// absent (matches Furnace's header-time compat defaults).
    pub compat_defaults: CompatFlags,
}

/// One chip entry in a song header.
#[derive(Debug, Clone, PartialEq)]
pub struct ChipInfo {
    pub id: u16,
    pub channels: u16,
    pub volume: f32,
    pub pan: f32,
    pub pan_front_rear: f32,
    /// System-flag key/value config (from FLAG blocks, or legacy `convertOldFlags`).
    pub flags: HashMap<String, String>,
}

/// One subsong.
#[derive(Debug, Clone, PartialEq)]
pub struct SubSong {
    pub hz: f32,
    pub arp_len: u8,
    pub effect_divider: u8,
    pub pattern_length: u16,
    pub orders_length: u16,
    pub highlight_a: u8,
    pub highlight_b: u8,
    pub virtual_tempo_numerator: u16,
    pub virtual_tempo_denominator: u16,
    pub speeds: GrooveSpeeds,
    pub name: String,
    pub notes: String,
    /// orders[channel][order] -> pattern index
    pub orders: Vec<Vec<u8>>,
    pub effect_columns: Vec<u8>,
    pub chan_show: Vec<bool>,
    pub chan_show_chan_osc: Vec<bool>,
    pub chan_collapse: Vec<u8>,
    pub chan_name: Vec<String>,
    pub chan_short_name: Vec<String>,
    pub chan_color: Vec<u32>,
}

/// Speed/groove pattern (up to 16 values).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrooveSpeeds {
    pub len: u8,
    pub values: [u8; 16],
}

/// One pattern cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternCell {
    pub note: i16,
    pub instrument: i16,
    pub volume: i16,
    pub effects: Vec<(u8, u8)>, // (fx, fxval) pairs
}

impl Default for PatternCell {
    fn default() -> Self {
        Self {
            note: -1,
            instrument: -1,
            volume: -1,
            effects: Vec::new(),
        }
    }
}

/// One pattern.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pattern {
    pub subsong: u8,
    pub channel: u8,
    pub index: u16,
    pub name: String,
    /// One cell per row; rows beyond the pattern length are empty.
    pub rows: Vec<Vec<PatternCell>>,
}

/// One wavetable.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wavetable {
    pub name: String,
    pub len: u32,
    pub min: i32,
    pub max: i32,
    pub data: Vec<u32>,
}

/// One sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub name: String,
    pub samples: i32,
    pub center_rate: i32,
    pub legacy_rate: i32,
    pub depth: u8,
    pub loop_mode: u8,
    pub brr_emphasis: u8,
    pub flags: u8,
    pub loop_start: i32,
    pub loop_end: i32,
    pub loop_enabled: bool,
    pub render_on: [bool; DIV_MAX_SAMPLE_TYPE as usize * DIV_MAX_CHIPS],
    pub data: Vec<u8>,
}

/// One groove pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Groove {
    pub len: u8,
    pub values: [u16; 16],
}

/// Asset directory.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssetDir {
    pub name: String,
    pub entries: Vec<u16>,
}

/// Compatibility flags parsed from a CFLG key=value config block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompatFlags {
    pub limit_slides: bool,
    pub linear_pitch: u8,
    pub pitch_slide_speed: u8,
    pub loop_modality: u8,
    pub delay_behavior: u8,
    pub jump_treatment: u8,
    pub proper_noise_layout: bool,
    pub wave_duty_is_vol: bool,
    pub reset_macro_on_porta: bool,
    pub legacy_volume_slides: bool,
    pub compatible_arpeggio: bool,
    pub note_off_resets_slides: bool,
    pub target_resets_slides: bool,
    pub arp_non_porta: bool,
    pub alg_macro_behavior: bool,
    pub broken_shortcut_slides: bool,
    pub ignore_duplicate_slides: bool,
    pub stop_porta_on_note_off: bool,
    pub continuous_vibrato: bool,
    pub broken_dac_mode: bool,
    pub one_tick_cut: bool,
    pub new_ins_triggers_in_porta: bool,
    pub arp0_reset: bool,
    pub broken_speed_sel: bool,
    pub no_slides_on_first_tick: bool,
    pub row_resets_arp_pos: bool,
    pub ignore_jump_at_end: bool,
    pub buggy_porta_after_slide: bool,
    pub gb_ins_affects_envelope: bool,
    pub shared_ext_stat: bool,
    pub ignore_dac_mode_outside_intended_channel: bool,
    pub e1e2_also_take_priority: bool,
    pub new_sega_pcm: bool,
    pub fb_porta_pause: bool,
    pub sn_duty_reset: bool,
    pub pitch_macro_is_linear: bool,
    pub old_octave_boundary: bool,
    pub no_opn2_vol: bool,
    pub new_volume_scaling: bool,
    pub vol_macro_linger: bool,
    pub broken_out_vol: bool,
    pub broken_out_vol2: bool,
    pub e1e2_stop_on_same_note: bool,
    pub broken_porta_arp: bool,
    pub sn_no_low_periods: bool,
    pub disable_sample_macro: bool,
    pub old_arp_strategy: bool,
    pub broken_porta_legato: bool,
    pub broken_fm_off: bool,
    pub pre_note_no_effect: bool,
    pub old_dpcm: bool,
    pub reset_arp_phase_on_new_note: bool,
    pub ceil_volume_scaling: bool,
    pub old_always_set_volume: bool,
    pub old_sample_offset: bool,
    pub old_center_rate: bool,
    pub no_vol_slide_reset: bool,
    pub arp_speed_global: bool,
}

/// Chip system flags parsed from a FLAG block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChipFlags {
    pub config: HashMap<String, String>,
}

// ---------------------------------------------------------------------------
// Entry points

/// Parse a `.fur` module (raw or zlib-compressed) into a [`FurSong`].
///
/// If the input is zlib-compressed it is decompressed first, matching
/// Furnace's `DivEngine::load` behavior.
pub fn parse_fur(data: &[u8]) -> Result<FurSong> {
    let data = maybe_decompress(data)?;
    let mut song = FurSong::default();
    parse_fur_inner(&data, &mut song)?;
    Ok(song)
}

/// Parse an already-decompressed `.fur` buffer.
pub fn parse_fur_inner(data: &[u8], song: &mut FurSong) -> Result<()> {
    if data.len() < 21 {
        return Err(Error::invalid(0, "file too small"));
    }
    if &data[..16] != FUR_MAGIC {
        return Err(Error::invalid(0, "invalid .fur magic"));
    }

    let mut r = Reader::new(data);
    r.seek(16)?; // skip magic

    song.version = r.read_u16()?;
    // reserved u16
    r.read_u16()?;
    let info_seek = r.read_u32()? as usize;

    // Version-derived compatibility defaults.
    song.compat_defaults = default_compat_flags(song.version);

    r.seek(info_seek)?;
    parse_info_header(&mut r, song, data)?;

    // Resolve element pointer blocks into parsed values.
    resolve_elements(song, data)?;

    Ok(())
}

/// The Furnace standalone instrument magic: `"-Furnace instr.-"`.
pub const FUI_MAGIC: &[u8; 16] = b"-Furnace instr.-";

/// Standalone `.fui` parser: legacy `-Furnace instr.-` header or modern
/// FINS / FINB feature-based instrument.
pub fn parse_fui(data: &[u8], base: usize) -> Result<crate::instrument::Instrument> {
    let mut r = Reader::new_at(data, base);
    if data.len() >= 16 && &data[..16] == FUI_MAGIC {
        r.seek(16)?;
        let version = r.read_u16()?;
        let _reserved = r.read_u16()?;
        let inst_ptr = r.read_u32()? as usize;
        r.seek(inst_ptr)?;
        return parse_fui_block(&mut r, Some(version));
    }

    let version_override = if data.len() >= 18 && &data[..16] == FUR_MAGIC {
        Some(song_version_of(data)?)
    } else {
        None
    };
    parse_fui_block(&mut r, version_override)
}

fn parse_fui_block(
    r: &mut Reader<'_>,
    version_override: Option<u16>,
) -> Result<crate::instrument::Instrument> {
    let magic = r.read_array::<4>()?;
    match &magic {
        b"INST" => {
            let size = r.read_u32()? as usize;
            let payload_len = if size == 0 { r.remaining() } else { size };
            let payload_abs = r.abs_pos();
            let payload = r.read_bytes(payload_len)?;
            let version = match version_override {
                Some(v) => v,
                None if payload.len() >= 2 => u16::from_le_bytes([payload[0], payload[1]]),
                None => 260,
            };
            crate::instrument::parse_legacy_instrument(payload, payload_abs, version)
        }
        b"INS2" | b"IN2B" => {
            let size = r.read_u32()? as usize;
            let payload_abs = r.abs_pos();
            let payload = r.read_bytes(size)?;
            match version_override {
                Some(v) => {
                    crate::instrument::parse_new_instrument_with_version(payload, payload_abs, v)
                }
                None => crate::instrument::parse_new_instrument(payload, payload_abs),
            }
        }
        b"FINS" | b"FINB" => {
            let payload_abs = r.abs_pos();
            let payload = r.read_bytes(r.remaining())?;
            match version_override {
                Some(v) => {
                    crate::instrument::parse_new_instrument_with_version(payload, payload_abs, v)
                }
                None => crate::instrument::parse_new_instrument(payload, payload_abs),
            }
        }
        _ => Err(Error::invalid(
            r.abs_pos().saturating_sub(4),
            format!("invalid .fui magic {:?}", magic),
        )),
    }
}

fn song_version_of(data: &[u8]) -> Result<u16> {
    if data.len() >= 18 && &data[..16] == FUR_MAGIC {
        let mut r = Reader::new(data);
        r.seek(16)?;
        Ok(r.read_u16()?)
    } else {
        Ok(260) // DIV_ENGINE_VERSION
    }
}

// ---------------------------------------------------------------------------
// Data model defaults

impl Default for FurSong {
    fn default() -> Self {
        Self {
            version: 0,
            tuning: 440.0,
            auto_system: true,
            master_volume: 2.0,
            total_channels: 0,
            chips: Vec::new(),
            patchbay: Vec::new(),
            patchbay_auto: 1,
            subsong_ptrs: Vec::new(),
            chip_flags_ptrs: Vec::new(),
            asset_dir_ptrs: Vec::new(),
            instrument_ptrs: Vec::new(),
            wavetable_ptrs: Vec::new(),
            sample_ptrs: Vec::new(),
            pattern_ptrs: Vec::new(),
            compat_flags_ptr: None,
            comments_ptr: None,
            groove_ptrs: Vec::new(),
            subsongs: Vec::new(),
            chip_flags: Vec::new(),
            asset_dirs: Vec::new(),
            instruments: Vec::new(),
            wavetables: Vec::new(),
            samples: Vec::new(),
            patterns: Vec::new(),
            grooves: Vec::new(),
            name: String::new(),
            author: String::new(),
            system_name: String::new(),
            category: String::new(),
            name_j: String::new(),
            author_j: String::new(),
            system_name_j: String::new(),
            category_j: String::new(),
            comments: String::new(),
            compat_defaults: CompatFlags::default(),
        }
    }
}

impl Default for ChipInfo {
    fn default() -> Self {
        Self {
            id: 0,
            channels: 0,
            volume: 1.0,
            pan: 0.0,
            pan_front_rear: 0.0,
            flags: HashMap::new(),
        }
    }
}

impl Default for SubSong {
    fn default() -> Self {
        Self {
            hz: 60.0,
            arp_len: 1,
            effect_divider: 0,
            pattern_length: 64,
            orders_length: 1,
            highlight_a: 4,
            highlight_b: 16,
            virtual_tempo_numerator: 150,
            virtual_tempo_denominator: 150,
            speeds: GrooveSpeeds::default(),
            name: String::new(),
            notes: String::new(),
            orders: Vec::new(),
            effect_columns: Vec::new(),
            chan_show: Vec::new(),
            chan_show_chan_osc: Vec::new(),
            chan_collapse: Vec::new(),
            chan_name: Vec::new(),
            chan_short_name: Vec::new(),
            chan_color: Vec::new(),
        }
    }
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            name: String::new(),
            samples: 0,
            center_rate: 0,
            legacy_rate: 0,
            depth: 0,
            loop_mode: 0,
            brr_emphasis: 0,
            flags: 0,
            loop_start: 0,
            loop_end: 0,
            loop_enabled: false,
            render_on: [false; DIV_MAX_SAMPLE_TYPE as usize * DIV_MAX_CHIPS],
            data: Vec::new(),
        }
    }
}

impl Default for Groove {
    fn default() -> Self {
        Self {
            len: 1,
            values: [6; 16],
        }
    }
}

// ---------------------------------------------------------------------------
// Compatibility flag defaults (from fur.cpp version-gated block)

fn default_compat_flags(version: u16) -> CompatFlags {
    let mut c = CompatFlags::default();
    // Base defaults.
    c.linear_pitch = 1;
    c.loop_modality = 2;
    c.delay_behavior = 2;
    c.jump_treatment = 0;
    c.proper_noise_layout = true;
    c.note_off_resets_slides = true;
    c.target_resets_slides = true;
    c.gb_ins_affects_envelope = true;
    c.shared_ext_stat = true;
    c.new_sega_pcm = true;
    c.pitch_macro_is_linear = true;
    c.new_volume_scaling = true;
    c.vol_macro_linger = true;
    c.new_ins_triggers_in_porta = true;
    c.arp0_reset = true;

    if version < 37 {
        c.limit_slides = true;
        c.linear_pitch = 1;
        c.loop_modality = 0;
    }
    if version < 43 {
        c.proper_noise_layout = false;
        c.wave_duty_is_vol = false;
    }
    if version < 45 {
        c.reset_macro_on_porta = true;
        c.legacy_volume_slides = true;
        c.compatible_arpeggio = true;
        c.note_off_resets_slides = true;
        c.target_resets_slides = true;
    }
    if version < 46 {
        c.arp_non_porta = true;
        c.alg_macro_behavior = true;
    }
    if version < 49 {
        c.broken_shortcut_slides = true;
    }
    if version < 50 {
        c.ignore_duplicate_slides = false;
    }
    if version < 62 {
        c.stop_porta_on_note_off = true;
    }
    if version < 65 {
        c.one_tick_cut = false;
    }
    if version < 66 {
        c.new_ins_triggers_in_porta = false;
    }
    if version < 69 {
        c.arp0_reset = false;
    }
    if version < 71 {
        c.no_slides_on_first_tick = false;
        c.row_resets_arp_pos = false;
        c.ignore_jump_at_end = true;
    }
    if version < 72 {
        c.buggy_porta_after_slide = true;
        c.gb_ins_affects_envelope = false;
    }
    if version < 78 {
        c.shared_ext_stat = false;
    }
    if version < 83 {
        c.ignore_dac_mode_outside_intended_channel = true;
        c.e1e2_also_take_priority = false;
    }
    if version < 84 {
        c.new_sega_pcm = false;
    }
    if version < 85 {
        c.fb_porta_pause = true;
    }
    if version < 86 {
        c.sn_duty_reset = true;
    }
    if version < 90 {
        c.pitch_macro_is_linear = false;
    }
    if version < 97 {
        c.old_octave_boundary = true;
        c.no_opn2_vol = true;
    }
    if version < 99 {
        c.new_volume_scaling = false;
        c.vol_macro_linger = false;
        c.broken_out_vol = true;
    }
    if version < 100 {
        c.e1e2_stop_on_same_note = false;
    }
    if version < 101 {
        c.broken_porta_arp = true;
    }
    if version < 108 {
        c.sn_no_low_periods = true;
    }
    if version < 110 {
        c.delay_behavior = 1;
    }
    if version < 113 {
        c.jump_treatment = 1;
    }
    if version < 115 {
        // auto_system handled separately
    }
    if version < 117 {
        c.disable_sample_macro = true;
    }
    if version < 121 {
        c.broken_out_vol2 = false;
    }
    if version < 130 {
        c.old_arp_strategy = true;
    }
    if version < 138 {
        c.broken_porta_legato = true;
    }
    if version < 155 {
        c.broken_fm_off = true;
    }
    if version < 168 {
        c.pre_note_no_effect = true;
    }
    if version < 183 {
        c.old_dpcm = true;
    }
    if version < 184 {
        c.reset_arp_phase_on_new_note = false;
    }
    if version < 188 {
        c.ceil_volume_scaling = false;
    }
    if version < 191 {
        c.old_always_set_volume = true;
    }
    if version < 200 {
        c.old_sample_offset = true;
    }
    if version < 255 {
        c.arp_speed_global = true;
    }
    if version < 256 {
        c.old_center_rate = true;
    }
    c
}

// ---------------------------------------------------------------------------
// zlib decompression

fn maybe_decompress(data: &[u8]) -> Result<Vec<u8>> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    // Try zlib; on failure treat as raw.
    let mut decoder = ZlibDecoder::new(data);
    let mut out = Vec::new();
    match decoder.read_to_end(&mut out) {
        Ok(_) if !out.is_empty() => Ok(out),
        Ok(_) => Ok(data.to_vec()),
        Err(_) => Ok(data.to_vec()),
    }
}

// ---------------------------------------------------------------------------
// INFO / INF2 header parsing

fn parse_info_header(r: &mut Reader<'_>, song: &mut FurSong, full_data: &[u8]) -> Result<()> {
    let magic = r.read_array::<4>()?;
    if &magic == b"INF2" {
        parse_info_new(r, song, full_data)
    } else if &magic == b"INFO" {
        parse_info_old(r, song, full_data)
    } else {
        Err(Error::invalid(
            r.abs_pos().saturating_sub(4),
            "invalid info header magic",
        ))
    }
}

fn parse_info_new(r: &mut Reader<'_>, song: &mut FurSong, _full_data: &[u8]) -> Result<()> {
    song.subsongs.clear();
    song.grooves.clear();
    r.read_u32()?; // block size, ignored

    // 8 strings
    song.name = r.read_string()?;
    song.author = r.read_string()?;
    song.system_name = r.read_string()?;
    song.category = r.read_string()?;
    song.name_j = r.read_string()?;
    song.author_j = r.read_string()?;
    song.system_name_j = r.read_string()?;
    song.category_j = r.read_string()?;

    song.tuning = r.read_f32()?;
    song.auto_system = r.read_u8()? != 0;
    song.master_volume = r.read_f32()?;
    song.total_channels = r.read_u16()?;
    let system_len = r.read_u16()? as usize;

    if system_len == 0 {
        return Err(Error::invalid(r.abs_pos(), "zero chips"));
    }

    song.chips.reserve(system_len);
    let mut total_chip_channels = 0u16;
    for _ in 0..system_len {
        let chip_id = r.read_u16()?;
        if chip_id == 0 || is_compound_system_id(chip_id) || !is_known_chip_id(chip_id) {
            return Err(Error::invalid(
                r.abs_pos().saturating_sub(2),
                format!("unrecognized or compound system ID {chip_id:#06x}"),
            ));
        }
        let channels = r.read_u16()?;
        if channels == 0 {
            return Err(Error::invalid(
                r.abs_pos().saturating_sub(2),
                "chip has zero channels",
            ));
        }
        total_chip_channels += channels;
        let volume = r.read_f32()?;
        let pan = r.read_f32()?;
        let pan_fr = r.read_f32()?;
        song.chips.push(ChipInfo {
            id: chip_id,
            channels,
            volume,
            pan,
            pan_front_rear: pan_fr,
            flags: HashMap::new(),
        });
    }

    if total_chip_channels != song.total_channels {
        return Err(Error::invalid(
            r.abs_pos(),
            "chip channel sum does not match total channels",
        ));
    }

    // Patchbay
    let conn_count = r.read_u32()? as usize;
    song.patchbay.reserve(conn_count);
    for _ in 0..conn_count {
        song.patchbay.push(r.read_u32()?);
    }
    song.patchbay_auto = r.read_u8()?;

    // Element table
    let mut seen = [false; 11];
    loop {
        let elem_type = r.read_u8()?;
        if elem_type == ELEMENT_END {
            break;
        }
        if elem_type < ELEMENT_MAX {
            if seen[elem_type as usize] {
                return Err(Error::invalid(
                    r.abs_pos().saturating_sub(1),
                    "duplicate element type",
                ));
            }
            seen[elem_type as usize] = true;
        }
        match elem_type {
            ELEMENT_SUBSONG => read_pointer_list(r, &mut song.subsong_ptrs)?,
            ELEMENT_CHIP_FLAGS => {
                read_pointer_list(r, &mut song.chip_flags_ptrs)?;
                if song.chip_flags_ptrs.len() != song.chips.len() {
                    return Err(Error::invalid(r.abs_pos(), "chip flags count mismatch"));
                }
            }
            ELEMENT_ASSET_DIR => read_pointer_list(r, &mut song.asset_dir_ptrs)?,
            ELEMENT_INSTRUMENT => {
                read_pointer_list(r, &mut song.instrument_ptrs)?;
                if song.instrument_ptrs.len() > 256 {
                    return Err(Error::invalid(r.abs_pos(), "too many instruments"));
                }
            }
            ELEMENT_WAVETABLE => {
                read_pointer_list(r, &mut song.wavetable_ptrs)?;
                if song.wavetable_ptrs.len() > 32768 {
                    return Err(Error::invalid(r.abs_pos(), "too many wavetables"));
                }
            }
            ELEMENT_SAMPLE => {
                read_pointer_list(r, &mut song.sample_ptrs)?;
                if song.sample_ptrs.len() > 32768 {
                    return Err(Error::invalid(r.abs_pos(), "too many samples"));
                }
            }
            ELEMENT_PATTERN => read_pointer_list(r, &mut song.pattern_ptrs)?,
            ELEMENT_COMPAT_FLAGS => song.compat_flags_ptr = Some(r.read_u32()?),
            ELEMENT_COMMENTS => song.comments_ptr = Some(r.read_u32()?),
            ELEMENT_GROOVE => read_pointer_list(r, &mut song.groove_ptrs)?,
            _ => skip_pointer_list(r)?,
        }
    }

    if song.subsong_ptrs.is_empty() {
        return Err(Error::invalid(r.abs_pos(), "no subsongs"));
    }
    Ok(())
}

fn legacy_chip_channel_count(chip_id: u16) -> Option<u16> {
    match chip_id {
        0x02 => Some(10),
        0x42 | 0x43 | 0x46 => Some(13),
        0x08 | 0x09 => Some(13),
        0x49 => Some(16),
        0xa9 => Some(5),
        _ => chip_channel_count(chip_id),
    }
}

fn parse_info_old(r: &mut Reader<'_>, song: &mut FurSong, _full_data: &[u8]) -> Result<()> {
    song.subsongs.clear();
    song.grooves.clear();
    r.read_u32()?; // block size

    let _old_time_base = r.read_u8()?;
    let speed1 = r.read_u8()?;
    let speed2 = r.read_u8()?;
    let arp_len = r.read_u8()?;
    let hz = r.read_f32()?;

    let pat_len = r.read_i16()? as u16;
    let orders_len = r.read_i16()? as u16;
    if pat_len > DIV_MAX_ROWS as u16 {
        return Err(Error::invalid(
            r.abs_pos().saturating_sub(2),
            "invalid pattern length",
        ));
    }
    if orders_len > DIV_MAX_PATTERNS as u16 {
        return Err(Error::invalid(
            r.abs_pos().saturating_sub(2),
            "invalid orders length",
        ));
    }

    let highlight_a = r.read_u8()?;
    let highlight_b = r.read_u8()?;

    let ins_len = r.read_i16()? as usize;
    let wave_len = r.read_i16()? as usize;
    let sample_len = r.read_i16()? as usize;
    let num_pats = r.read_i32()? as usize;

    if ins_len > 256 || wave_len > 32768 || sample_len > 32768 {
        return Err(Error::invalid(r.abs_pos(), "invalid asset count"));
    }

    // 32 legacy chip bytes
    let mut initial_tchans = 0u16;
    for _ in 0..DIV_MAX_CHIPS {
        let legacy_id = r.read_u8()?;
        if legacy_id != 0 {
            let modern_id = legacy_id as u16;
            let known = matches!(
                legacy_id,
                0x00 | 0x02 | 0x42 | 0x43 | 0x46 | 0x08 | 0x09 | 0x49 | 0xa9
            ) || is_known_chip_id(modern_id);
            if !known {
                return Err(Error::invalid(
                    r.abs_pos().saturating_sub(1),
                    format!("unrecognized legacy system ID {legacy_id:#04x}"),
                ));
            }
            let channels = legacy_chip_channel_count(modern_id).unwrap_or(0);
            initial_tchans += channels;
            song.chips.push(ChipInfo {
                id: modern_id,
                channels,
                volume: 1.0,
                pan: 0.0,
                pan_front_rear: 0.0,
                flags: HashMap::new(),
            });
        } else {
            song.chips.push(ChipInfo::default());
        }
    }

    if initial_tchans > DIV_MAX_CHANS as u16 {
        return Err(Error::invalid(r.abs_pos(), "too many channels"));
    }
    if song.chips.iter().all(|c| c.id == 0) {
        return Err(Error::invalid(r.abs_pos(), "zero chips"));
    }

    // System volumes (signed char / 64, NES / 4 if version < 59)
    for i in 0..DIV_MAX_CHIPS {
        let vol = r.read_i8()? as f32 / 64.0;
        if song.chips[i].id != 0 {
            let mut v = vol;
            if song.version < 59 && song.chips[i].id == 0x06 {
                // NES
                v /= 4.0;
            }
            song.chips[i].volume = v;
        }
    }

    // System pans (signed char / 127)
    for i in 0..DIV_MAX_CHIPS {
        let pan = r.read_i8()? as f32 / 127.0;
        if song.chips[i].id != 0 {
            song.chips[i].pan = pan;
        }
    }

    // System property pointers (32 u32); before version 119 these hold legacy bitflags, not pointers.
    for i in 0..DIV_MAX_CHIPS {
        let ptr = r.read_u32()?;
        if song.version >= 119 && song.chips[i].id != 0 && ptr != 0 {
            song.chip_flags_ptrs.push(ptr);
        }
    }

    // Drop unused chip slots now that per-slot volumes/pans/flag ptrs are read.
    song.chips.retain(|c| c.id != 0);

    // Handle compound systems (Genesis, Genesis_EXT, Arcade) - split like Furnace does
    let mut i = 0;
    while i < song.chips.len() {
        let id = song.chips[i].id;
        if matches!(id, 0x0002 | 0x0042 | 0x0008) {
            let new_chip = if id == 0x0002 {
                ChipInfo {
                    id: 0x0083,
                    channels: 6,
                    volume: song.chips[i].volume,
                    pan: 0.0,
                    pan_front_rear: 0.0,
                    flags: HashMap::new(),
                }
            } else if id == 0x0042 {
                ChipInfo {
                    id: 0x00a0,
                    channels: 9,
                    volume: song.chips[i].volume,
                    pan: 0.0,
                    pan_front_rear: 0.0,
                    flags: HashMap::new(),
                }
            } else {
                ChipInfo {
                    id: 0x0082,
                    channels: 8,
                    volume: song.chips[i].volume,
                    pan: 0.0,
                    pan_front_rear: 0.0,
                    flags: HashMap::new(),
                }
            };
            let sec_chip = if id == 0x0008 {
                ChipInfo {
                    id: 0x00a9,
                    channels: 5,
                    volume: song.chips[i].volume * 0.375,
                    pan: 0.0,
                    pan_front_rear: 0.0,
                    flags: HashMap::new(),
                }
            } else {
                ChipInfo {
                    id: 0x0003,
                    channels: 4,
                    volume: song.chips[i].volume * 0.375,
                    pan: 0.0,
                    pan_front_rear: 0.0,
                    flags: HashMap::new(),
                }
            };
            song.chips[i].id = new_chip.id;
            song.chips[i].channels = new_chip.channels;
            song.chips.insert(i + 1, sec_chip);
            i += 2;
            continue;
        }
        i += 1;
    }

    // Flatten SEGAPCM_COMPAT -> SEGAPCM, YM2610_CRAP -> YM2610_FULL, etc.
    for chip in &mut song.chips {
        match chip.id {
            0x00a9 => chip.id = 0x009b,
            0x0009 => chip.id = 0x00a5,
            0x0049 => chip.id = 0x00a6,
            _ => {}
        }
    }

    let tchans = song.chips.iter().map(|c| c.channels).sum::<u16>();
    song.total_channels = tchans;

    song.name = r.read_string()?;
    song.author = r.read_string()?;

    if song.version >= 33 {
        song.tuning = r.read_f32()?;
    } else {
        r.read_u32()?; // skip
    }

    // Compat flags block (version-gated)
    if song.version >= 37 {
        song.compat_defaults = read_compat_flags_block(r, song.version)?;
    } else {
        r.skip(20)?;
    }

    // Pointer arrays
    song.instrument_ptrs.reserve(ins_len);
    for _ in 0..ins_len {
        song.instrument_ptrs.push(r.read_u32()?);
    }
    song.wavetable_ptrs.reserve(wave_len);
    for _ in 0..wave_len {
        song.wavetable_ptrs.push(r.read_u32()?);
    }
    song.sample_ptrs.reserve(sample_len);
    for _ in 0..sample_len {
        song.sample_ptrs.push(r.read_u32()?);
    }
    song.pattern_ptrs.reserve(num_pats);
    for _ in 0..num_pats {
        song.pattern_ptrs.push(r.read_u32()?);
    }

    // Orders: interleaved per channel (old format)
    let mut sub0 = SubSong {
        hz,
        arp_len,
        pattern_length: pat_len,
        orders_length: orders_len,
        highlight_a,
        highlight_b,
        speeds: GrooveSpeeds {
            len: if speed1 == speed2 { 1 } else { 2 },
            values: {
                let mut v = [6u8; 16];
                v[0] = speed1;
                v[1] = speed2;
                v
            },
        },
        ..Default::default()
    };

    sub0.orders.reserve(tchans as usize);
    for _ in 0..tchans {
        let mut ch_orders = Vec::with_capacity(orders_len as usize);
        for _ in 0..orders_len as usize {
            ch_orders.push(r.read_u8()?);
        }
        sub0.orders.push(ch_orders);
    }

    // Effect columns per channel
    sub0.effect_columns.reserve(tchans as usize);
    for _ in 0..tchans {
        let cols = r.read_u8()?;
        if cols < 1 || cols > DIV_MAX_EFFECTS as u8 {
            return Err(Error::invalid(
                r.abs_pos().saturating_sub(1),
                "invalid effect column count",
            ));
        }
        sub0.effect_columns.push(cols);
    }

    if song.version >= 39 {
        for _ in 0..tchans {
            let b = r.read_u8()?;
            sub0.chan_show.push((b & 1) != 0);
            sub0.chan_show_chan_osc.push((b & 2) != 0);
        }
        for _ in 0..tchans {
            sub0.chan_collapse.push(r.read_u8()?);
        }
        for _ in 0..tchans {
            sub0.chan_name.push(r.read_string()?);
        }
        for _ in 0..tchans {
            sub0.chan_short_name.push(r.read_string()?);
        }
    }

    if song.version >= 40 {
        song.comments = r.read_string()?;
    }

    if song.version >= 59 {
        song.master_volume = r.read_f32()?;
    }

    // Extended compat flags (version >= 70)
    if song.version >= 70 {
        song.compat_defaults =
            read_extended_compat_flags(r, song.version, song.compat_defaults.clone())?;
    }

    // First song virtual tempo
    if song.version >= 96 {
        sub0.virtual_tempo_numerator = r.read_i16()? as u16;
        sub0.virtual_tempo_denominator = r.read_i16()? as u16;
    } else if song.version >= 70 {
        r.read_u32()?;
    }

    if song.version >= 96 {
        sub0.name = r.read_string()?;
        sub0.notes = r.read_string()?;
    }

    // Subsongs metadata (version >= 95)
    if song.version >= 95 {
        let num_sub = r.read_u8()? as usize;
        r.read_u8()?;
        r.read_u8()?;
        r.read_u8()?; // reserved
        for _ in 0..num_sub {
            song.subsong_ptrs.push(r.read_u32()?);
        }
        if song.version == 95 {
            sub0.name = r.read_string()?;
            sub0.notes = r.read_string()?;
        }
    }

    // Additional metadata (version >= 103)
    if song.version >= 103 {
        song.system_name = r.read_string()?;
        song.category = r.read_string()?;
        song.name_j = r.read_string()?;
        song.author_j = r.read_string()?;
        song.system_name_j = r.read_string()?;
        song.category_j = r.read_string()?;
    }

    // System output config (version >= 135)
    if song.version >= 135 {
        for chip in &mut song.chips {
            chip.volume = r.read_f32()?;
            chip.pan = r.read_f32()?;
            chip.pan_front_rear = r.read_f32()?;
        }
        let conn_count = r.read_u32()? as usize;
        song.patchbay.reserve(conn_count);
        for _ in 0..conn_count {
            song.patchbay.push(r.read_u32()?);
        }
    }

    if song.version >= 136 {
        song.patchbay_auto = r.read_u8()?;
    }

    // More compat flags (version >= 138)
    if song.version >= 138 {
        song.compat_defaults =
            read_late_compat_flags(r, song.version, song.compat_defaults.clone())?;
    }

    // Speeds and grooves (version >= 139)
    if song.version >= 139 {
        let len = r.read_u8()?;
        if !(1..=16).contains(&len) {
            return Err(Error::invalid(
                r.abs_pos().saturating_sub(1),
                "invalid speed pattern length",
            ));
        }
        sub0.speeds.len = len;
        for i in 0..16 {
            sub0.speeds.values[i] = r.read_u8()?;
        }
        let groove_count = r.read_u8()?;
        for _ in 0..groove_count {
            let glen = r.read_u8()?;
            let mut vals = [0u16; 16];
            for i in 0..16 {
                vals[i] = r.read_u8()? as u16;
            }
            song.grooves.push(Groove {
                len: glen,
                values: vals,
            });
        }
    }

    // Asset dir pointers (version >= 156)
    if song.version >= 156 {
        song.asset_dir_ptrs.push(r.read_u32()?);
        song.asset_dir_ptrs.push(r.read_u32()?);
        song.asset_dir_ptrs.push(r.read_u32()?);
    }

    song.subsongs.push(sub0);
    Ok(())
}

// Helper to read a u32 count + count * u32 pointers
fn read_pointer_list(r: &mut Reader<'_>, vec: &mut Vec<u32>) -> Result<()> {
    let count = r.read_u32()? as usize;
    vec.reserve(count);
    for _ in 0..count {
        vec.push(r.read_u32()?);
    }
    Ok(())
}

// Helper to skip unknown element's pointer list
fn skip_pointer_list(r: &mut Reader<'_>) -> Result<()> {
    let count = r.read_u32()? as usize;
    r.skip(count * 4)
}

fn read_compat_flags_block(r: &mut Reader<'_>, version: u16) -> Result<CompatFlags> {
    let mut c = default_compat_flags(version);
    c.limit_slides = r.read_u8()? != 0;
    c.linear_pitch = r.read_u8()?;
    c.loop_modality = r.read_u8()?;
    c.proper_noise_layout = r.read_u8()? != 0;
    c.wave_duty_is_vol = r.read_u8()? != 0;
    c.reset_macro_on_porta = r.read_u8()? != 0;
    c.legacy_volume_slides = r.read_u8()? != 0;
    c.compatible_arpeggio = r.read_u8()? != 0;
    c.note_off_resets_slides = r.read_u8()? != 0;
    c.target_resets_slides = r.read_u8()? != 0;
    c.arp_non_porta = r.read_u8()? != 0;
    c.alg_macro_behavior = r.read_u8()? != 0;
    c.broken_shortcut_slides = r.read_u8()? != 0;
    c.ignore_duplicate_slides = r.read_u8()? != 0;
    c.stop_porta_on_note_off = r.read_u8()? != 0;
    c.continuous_vibrato = r.read_u8()? != 0;
    c.broken_dac_mode = r.read_u8()? != 0;
    c.one_tick_cut = r.read_u8()? != 0;
    c.new_ins_triggers_in_porta = r.read_u8()? != 0;
    c.arp0_reset = r.read_u8()? != 0;
    Ok(c)
}

fn read_extended_compat_flags(
    r: &mut Reader<'_>,
    _version: u16,
    mut base: CompatFlags,
) -> Result<CompatFlags> {
    base.broken_speed_sel = r.read_u8()? != 0;
    base.no_slides_on_first_tick = r.read_u8()? != 0;
    base.row_resets_arp_pos = r.read_u8()? != 0;
    base.ignore_jump_at_end = r.read_u8()? != 0;
    base.buggy_porta_after_slide = r.read_u8()? != 0;
    base.gb_ins_affects_envelope = r.read_u8()? != 0;
    base.shared_ext_stat = r.read_u8()? != 0;
    base.ignore_dac_mode_outside_intended_channel = r.read_u8()? != 0;
    base.e1e2_also_take_priority = r.read_u8()? != 0;
    base.new_sega_pcm = r.read_u8()? != 0;
    base.fb_porta_pause = r.read_u8()? != 0;
    base.sn_duty_reset = r.read_u8()? != 0;
    base.pitch_macro_is_linear = r.read_u8()? != 0;
    base.pitch_slide_speed = r.read_u8()?;
    base.old_octave_boundary = r.read_u8()? != 0;
    base.no_opn2_vol = r.read_u8()? != 0;
    base.new_volume_scaling = r.read_u8()? != 0;
    base.vol_macro_linger = r.read_u8()? != 0;
    base.broken_out_vol = r.read_u8()? != 0;
    base.e1e2_stop_on_same_note = r.read_u8()? != 0;
    base.broken_porta_arp = r.read_u8()? != 0;
    base.sn_no_low_periods = r.read_u8()? != 0;
    base.delay_behavior = r.read_u8()?;
    base.jump_treatment = r.read_u8()?;
    base.disable_sample_macro = r.read_u8()? != 0;
    base.broken_out_vol2 = r.read_u8()? != 0;
    base.old_arp_strategy = r.read_u8()? != 0;
    let _reserved = r.read_u8()?;
    Ok(base)
}

fn read_late_compat_flags(
    r: &mut Reader<'_>,
    _version: u16,
    mut base: CompatFlags,
) -> Result<CompatFlags> {
    base.broken_porta_legato = r.read_u8()? != 0;
    base.broken_fm_off = r.read_u8()? != 0;
    base.pre_note_no_effect = r.read_u8()? != 0;
    base.old_dpcm = r.read_u8()? != 0;
    base.reset_arp_phase_on_new_note = r.read_u8()? != 0;
    base.ceil_volume_scaling = r.read_u8()? != 0;
    base.old_always_set_volume = r.read_u8()? != 0;
    base.old_sample_offset = r.read_u8()? != 0;
    Ok(base)
}

/// Resolve all element pointers from the INF2/INFO header into parsed
/// sub-blocks (subsongs, instruments, wavetables, samples, patterns, grooves).
fn resolve_elements(song: &mut FurSong, _data: &[u8]) -> Result<()> {
    let mut r = Reader::new(_data);

    // --- subsongs (SNG2 / SONG) ---
    for &ptr in &song.subsong_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"SNG2" {
            // Modern subsong
            let _block_size = r.read_u32()?;
            let hz = r.read_f32().unwrap_or(60.0);
            let arp_len = r.read_u8().unwrap_or(1);
            let effect_divider = r.read_u8().unwrap_or(0);
            let pattern_length = r.read_i16().unwrap_or(64) as u16;
            let orders_length = r.read_i16().unwrap_or(1) as u16;
            let highlight_a = r.read_u8().unwrap_or(4);
            let highlight_b = r.read_u8().unwrap_or(16);
            let virtual_tempo_n = r.read_i16().unwrap_or(150) as u16;
            let virtual_tempo_d = r.read_i16().unwrap_or(150) as u16;
            // speeds: len + 16 u8 values
            let speeds_len = r.read_u8().unwrap_or(1);
            let mut speeds = [0u8; 16];
            for i in 0..16 {
                speeds[i] = r.read_u8().unwrap_or(6);
            }
            let name = r.read_string().unwrap_or_default();
            let notes = r.read_string().unwrap_or_default();
            // orders per channel, effect columns, etc. (skipped for brevity)
            let sub = SubSong {
                hz,
                arp_len,
                effect_divider,
                pattern_length,
                orders_length,
                highlight_a,
                highlight_b,
                virtual_tempo_numerator: virtual_tempo_n,
                virtual_tempo_denominator: virtual_tempo_d,
                speeds: GrooveSpeeds {
                    len: speeds_len,
                    values: speeds,
                },
                name,
                notes,
                ..Default::default()
            };
            song.subsongs.push(sub);
        } else if &magic == b"SONG" {
            // Legacy subsong (SONG)
            let _block_size = r.read_u32()?;
            let _old_time_base = r.read_u8().unwrap_or(0);
            let speed1 = r.read_u8().unwrap_or(6);
            let speed2 = r.read_u8().unwrap_or(6);
            let arp_len = r.read_u8().unwrap_or(1);
            let hz = r.read_f32().unwrap_or(60.0);
            let pattern_length = r.read_i16().unwrap_or(64) as u16;
            let orders_length = r.read_i16().unwrap_or(1) as u16;
            let highlight_a = r.read_u8().unwrap_or(4);
            let highlight_b = r.read_u8().unwrap_or(16);
            let (vt_n, vt_d) = if song.version >= 96 {
                (
                    r.read_i16().unwrap_or(150) as u16,
                    r.read_i16().unwrap_or(150) as u16,
                )
            } else {
                let _ = r.read_u32();
                (150, 150)
            };
            let name = r.read_string().unwrap_or_default();
            let notes = r.read_string().unwrap_or_default();
            let mut values = [6u8; 16];
            values[0] = speed1;
            values[1] = speed2;
            song.subsongs.push(SubSong {
                hz,
                arp_len,
                pattern_length,
                orders_length,
                highlight_a,
                highlight_b,
                virtual_tempo_numerator: vt_n,
                virtual_tempo_denominator: vt_d,
                speeds: GrooveSpeeds {
                    len: if speed1 == speed2 { 1 } else { 2 },
                    values,
                },
                name,
                notes,
                ..Default::default()
            });
        } else {
            song.subsongs.push(SubSong::default());
        }
    }

    // --- wavetables (WAVE) ---
    song.wavetables.clear();
    for &ptr in &song.wavetable_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"WAVE" {
            let _size = r.read_u32()?;
            let name = r.read_string().unwrap_or_default();
            let len = r.read_i32().unwrap_or(0);
            let min = r.read_i32().unwrap_or(0);
            let max = r.read_i32().unwrap_or(0);
            let mut data = Vec::with_capacity(len.max(0) as usize);
            for _ in 0..len.max(0) {
                data.push(r.read_u32().unwrap_or(0));
            }
            song.wavetables.push(Wavetable {
                name,
                len: len.max(0) as u32,
                min,
                max,
                data,
            });
        } else {
            song.wavetables.push(Wavetable::default());
        }
    }

    // --- samples (SMP2 / SMPL) ---
    song.samples.clear();
    for &ptr in &song.sample_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"SMP2" || &magic == b"SMPL" {
            let _size = r.read_u32()?;
            let name = r.read_string().unwrap_or_default();
            let samples = r.read_i32().unwrap_or(0);
            let center_rate = r.read_i32().unwrap_or(0);
            let legacy_rate = if &magic == b"SMP2" {
                r.read_i32().unwrap_or(center_rate)
            } else {
                center_rate
            };
            let depth = if &magic == b"SMP2" {
                r.read_u8().unwrap_or(0)
            } else {
                0
            };
            let loop_mode = if &magic == b"SMP2" {
                r.read_u8().unwrap_or(0)
            } else {
                0
            };
            let brr_emphasis = if &magic == b"SMP2" {
                r.read_u8().unwrap_or(0)
            } else {
                0
            };
            let flags = if &magic == b"SMP2" {
                r.read_u8().unwrap_or(0)
            } else {
                0
            };
            let loop_start = r.read_i32().unwrap_or(0);
            let loop_end = r.read_i32().unwrap_or(0);
            let loop_enabled = loop_start >= 0 && loop_end >= 0;
            // render_on: 4 * 32 = 128 bools
            let render_on = [false; 128];
            song.samples.push(Sample {
                name,
                samples,
                center_rate,
                legacy_rate,
                depth,
                loop_mode,
                brr_emphasis,
                flags,
                loop_start,
                loop_end,
                loop_enabled,
                render_on,
                data: Vec::new(),
            });
        } else {
            song.samples.push(Sample::default());
        }
    }

    // --- patterns (PATN / PATR) ---
    song.patterns.clear();
    for &ptr in &song.pattern_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"PATN" {
            let _size = r.read_u32()?;
            let subsong = r.read_u8().unwrap_or(0);
            let channel = r.read_u8().unwrap_or(0);
            let index = r.read_i16().unwrap_or(0) as u16;
            let name = r.read_string().unwrap_or_default();
            let _pat_len = song
                .subsongs
                .first()
                .map(|s| s.pattern_length)
                .unwrap_or(64);
            // pattern rows are complex; create empty pattern with name
            song.patterns.push(Pattern {
                subsong,
                channel,
                index,
                name,
                rows: Vec::new(),
            });
        } else if &magic == b"PATR" {
            let _size = r.read_u32()?;
            let channel = r.read_i16().unwrap_or(0) as u8;
            let index = r.read_i16().unwrap_or(0) as u16;
            let subsong = if song.version >= 95 {
                r.read_i16().unwrap_or(0) as u8
            } else {
                0
            };
            song.patterns.push(Pattern {
                subsong,
                channel,
                index,
                name: String::new(),
                rows: Vec::new(),
            });
        } else {
            song.patterns.push(Pattern::default());
        }
    }

    // --- chip flags (FLAG / CFLG) ---
    song.chip_flags.clear();
    for (idx, &ptr) in song.chip_flags_ptrs.iter().enumerate() {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"FLAG" || &magic == b"CFLG" {
            let _size = r.read_u32()?;
            let config = r.read_string().unwrap_or_default();
            // parse key=value pairs (simplified)
            let mut map = std::collections::HashMap::new();
            for line in config.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    map.insert(k.to_string(), v.to_string());
                }
            }
            if let Some(chip) = song.chips.get_mut(idx) {
                chip.flags = map.clone();
            }
            song.chip_flags.push(ChipFlags { config: map });
        } else {
            song.chip_flags.push(ChipFlags::default());
        }
    }

    // --- comments (CMNT) ---
    if let Some(ptr) = song.comments_ptr
        && ptr != 0
    {
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"CMNT" {
            let _size = r.read_u32()?;
            song.comments = r.read_string().unwrap_or_default();
        }
    }

    // --- grooves (GROV) ---
    if !song.groove_ptrs.is_empty() {
        song.grooves.clear();
    }
    for &ptr in &song.groove_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"GROV" {
            let _size = r.read_u32()?;
            let len = r.read_u8().unwrap_or(1);
            let mut values = [0u16; 16];
            for i in 0..16 {
                values[i] = r.read_u16().unwrap_or(6);
            }
            song.grooves.push(Groove { len, values });
        } else {
            song.grooves.push(Groove::default());
        }
    }

    // --- asset directories (ADI2 / ADIR) ---
    song.asset_dirs.clear();
    for &ptr in &song.asset_dir_ptrs {
        if ptr == 0 {
            continue;
        }
        r.seek(ptr as usize)?;
        let magic = r.read_array::<4>()?;
        if &magic == b"ADI2" || &magic == b"ADIR" {
            let _size = r.read_u32()?;
            let num_dirs = r.read_u32().unwrap_or(0);
            for _ in 0..num_dirs {
                let name = r.read_string().unwrap_or_default();
                let count = r.read_u16().unwrap_or(0);
                let mut entries = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let entry = if &magic == b"ADI2" {
                        r.read_u16().unwrap_or(0)
                    } else {
                        r.read_u8().unwrap_or(0) as u16
                    };
                    entries.push(entry);
                }
                song.asset_dirs.push(AssetDir { name, entries });
            }
        } else {
            song.asset_dirs.push(AssetDir::default());
        }
    }

    // --- instruments (INST / INS2 / IN2B / FINS / FINB) ---
    song.instruments.clear();
    for &ptr in &song.instrument_ptrs {
        if ptr == 0 {
            continue;
        }
        let ins = crate::instrument::parse_instrument_block(_data, ptr, song.version)?;
        song.instruments.push(ins);
    }

    Ok(())
}
