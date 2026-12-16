//! Furnace instrument formats.
//!
//! This module implements both the legacy instrument format described in
//! `oldIns.md` (the `INST` block / old `.fui` files) and the feature-based
//! format described in `newIns.md` (`INS2` blocks and new `.fui` files).

use crate::error::{Error, Result};
use crate::reader::Reader;

/// Maximum macro length accepted by this parser.
const MAX_MACRO_LEN: usize = 65_536;

// Standard macro codes used by the modern feature format. The legacy format
// uses the same ordering for the first 20 macros.
pub const MACRO_VOL: usize = 0;
pub const MACRO_ARP: usize = 1;
pub const MACRO_DUTY: usize = 2;
pub const MACRO_WAVE: usize = 3;
pub const MACRO_PITCH: usize = 4;
pub const MACRO_EX1: usize = 5;
pub const MACRO_EX2: usize = 6;
pub const MACRO_EX3: usize = 7;
pub const MACRO_ALG: usize = 8;
pub const MACRO_FB: usize = 9;
pub const MACRO_FMS: usize = 10;
pub const MACRO_AMS: usize = 11;
pub const MACRO_PAN_L: usize = 12;
pub const MACRO_PAN_R: usize = 13;
pub const MACRO_PHASE_RESET: usize = 14;
pub const MACRO_EX4: usize = 15;
pub const MACRO_EX5: usize = 16;
pub const MACRO_EX6: usize = 17;
pub const MACRO_EX7: usize = 18;
pub const MACRO_EX8: usize = 19;
pub const MACRO_EX9: usize = 20;
pub const MACRO_EX10: usize = 21;
pub const STANDARD_MACRO_COUNT: usize = 22;

// Operator macro codes.
pub const OP_MACRO_AM: usize = 0;
pub const OP_MACRO_AR: usize = 1;
pub const OP_MACRO_DR: usize = 2;
pub const OP_MACRO_MULT: usize = 3;
pub const OP_MACRO_RR: usize = 4;
pub const OP_MACRO_SL: usize = 5;
pub const OP_MACRO_TL: usize = 6;
pub const OP_MACRO_DT2: usize = 7;
pub const OP_MACRO_RS: usize = 8;
pub const OP_MACRO_DT: usize = 9;
pub const OP_MACRO_D2R: usize = 10;
pub const OP_MACRO_SSG: usize = 11;
pub const OP_MACRO_DAM: usize = 12;
pub const OP_MACRO_DVB: usize = 13;
pub const OP_MACRO_EGT: usize = 14;
pub const OP_MACRO_KSL: usize = 15;
pub const OP_MACRO_SUS: usize = 16;
pub const OP_MACRO_VIB: usize = 17;
pub const OP_MACRO_WS: usize = 18;
pub const OP_MACRO_KSR: usize = 19;
pub const OPERATOR_MACRO_COUNT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstrumentFormat {
    Legacy,
    FeatureBased,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MacroWordSize {
    Unsigned8,
    Signed8,
    Signed16,
    #[default]
    Signed32,
}

impl MacroWordSize {
    fn from_bits(bits: u8) -> Self {
        match bits & 3 {
            0 => Self::Unsigned8,
            1 => Self::Signed8,
            2 => Self::Signed16,
            _ => Self::Signed32,
        }
    }
}

/// A single macro (envelope/sequence/ADSR/LFO).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macro {
    /// Macro code (see `MACRO_*` / `OP_MACRO_*`).
    pub code: u8,
    pub values: Vec<i32>,
    pub loop_point: i32,
    pub release_point: i32,
    /// Legacy arp mode, or the modern separate mode byte.
    pub mode: u8,
    /// Raw open/type/word-size byte. In the modern format bits 0-3 are stored
    /// here (bit 0 = open, bits 1-2 = type, bit 3 = instant release).
    pub open: u8,
    pub delay: u8,
    pub speed: u8,
    pub word_size: MacroWordSize,
}

impl Macro {
    pub fn new(code: u8) -> Self {
        Self {
            code,
            values: Vec::new(),
            loop_point: 255,
            release_point: 255,
            mode: 0,
            open: 0,
            delay: 0,
            speed: 1,
            word_size: MacroWordSize::Signed32,
        }
    }

    /// True if the macro editor shows this macro expanded.
    pub fn is_open(&self) -> bool {
        self.open & 1 != 0
    }

    /// Macro type stored in the low nibble of `open` in the modern format.
    /// 0 = sequence, 1 = ADSR, 2 = LFO.
    pub fn kind(&self) -> u8 {
        (self.open >> 1) & 3
    }

    /// Instant release flag (modern macro format, bit 3 of the open byte).
    pub fn instant_release(&self) -> bool {
        self.open & 8 != 0
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FmData {
    pub algorithm: u8,
    pub feedback: u8,
    pub fms: u8,
    pub ams: u8,
    pub operator_count: u8,
    pub opll_preset: u8,
    pub block: u8,
    pub fms_lfo: bool,
    pub ams_lfo: bool,
    pub trem_lfo: bool,
    /// OPZ-only extra LFO sensitivity fields from legacy instruments.
    pub opz_fms2: Option<u8>,
    pub opz_ams2: Option<u8>,
    pub fixed_drums: bool,
    pub kick_freq: u16,
    pub snare_hat_freq: u16,
    pub tom_top_freq: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FmOperator {
    pub am: u8,
    pub ar: u8,
    pub dr: u8,
    pub mult: u8,
    pub rr: u8,
    pub sl: u8,
    pub tl: u8,
    pub dt2: u8,
    pub rs: u8,
    pub dt: u8,
    pub d2r: u8,
    pub ssg_env: u8,
    pub dam: u8,
    pub dvb: u8,
    pub egt: u8,
    pub ksl: u8,
    pub sus: u8,
    pub vib: u8,
    pub ws: u8,
    pub ksr: u8,
    pub enabled: bool,
    /// KVS mode (0 off, 1 on, 2 automatic).
    pub kvs_mode: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoySequenceEntry {
    pub command: u8,
    pub data: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameBoyData {
    pub volume: u8,
    pub direction: u8,
    pub length: u8,
    pub sound_length: u8,
    pub sound_length_infinite: bool,
    pub double_wave: bool,
    pub software_envelope: bool,
    pub always_init_envelope: bool,
    pub hardware_sequence: Vec<GameBoySequenceEntry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct C64Data {
    pub triangle: bool,
    pub saw: bool,
    pub pulse: bool,
    pub noise: bool,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
    pub duty: u16,
    pub ring_mod: bool,
    pub osc_sync: bool,
    pub to_filter: bool,
    pub init_filter: bool,
    pub volume_macro_is_cutoff: bool,
    pub resonance: u8,
    pub low_pass: bool,
    pub band_pass: bool,
    pub high_pass: bool,
    pub channel3_off: bool,
    pub cutoff: u16,
    pub duty_macro_absolute: bool,
    pub filter_macro_absolute: bool,
    pub no_test: bool,
    pub reset_duty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMapEntry {
    /// The note key in the instrument's 180-note map.
    pub key_note: u16,
    /// The note to play / sample-map target. In the legacy format this is the
    /// raw 32-bit note-frequency value narrowed to 32 bits; in the modern
    /// format it is the 16-bit note value.
    pub note: i32,
    pub sample: i16,
    pub dpcm_freq: u8,
    pub dpcm_delta: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AmigaData {
    pub initial_sample: i16,
    /// Legacy mode byte: 0 = sample, 1 = wavetable.
    pub mode: u8,
    pub wavetable_length: u8,
    pub use_wave: bool,
    pub use_sample: bool,
    pub use_note_map: bool,
    pub wave_length: u8,
    pub note_map: Vec<NoteMapEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardData {
    pub macros: [Macro; STANDARD_MACRO_COUNT],
}

impl Default for StandardData {
    fn default() -> Self {
        let mut macros = std::array::from_fn(|i| Macro::new(i as u8));
        macros[MACRO_VOL].open = 1;
        Self { macros }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorMacros {
    pub macros: [Macro; OPERATOR_MACRO_COUNT],
}

impl Default for OperatorMacros {
    fn default() -> Self {
        let mut macros = std::array::from_fn(|i| Macro::new(i as u8));
        macros[OP_MACRO_TL].open = 1;
        Self { macros }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OplDrumsData {
    pub fixed_frequency_mode: bool,
    pub kick_frequency: u16,
    pub snare_hat_frequency: u16,
    pub tom_top_frequency: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Namco163Data {
    pub wave: u32,
    pub wave_position: u8,
    pub wave_length: u8,
    pub wave_mode: u8,
    pub per_channel_wave_position: bool,
    pub channel_wave_positions: [u8; 8],
    pub channel_wave_lengths: [u8; 8],
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FdsData {
    pub modulation_speed: u32,
    pub modulation_depth: u32,
    pub init_mod_table_with_first_wave: bool,
    pub modulation_table: [u8; 32],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WaveSynthData {
    pub first_wave: u32,
    pub second_wave: u32,
    pub rate_divider: u8,
    pub effect: u8,
    pub enabled: bool,
    pub global: bool,
    pub speed: u8,
    pub param1: u8,
    pub param2: u8,
    pub param3: u8,
    pub param4: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MultiPcmData {
    pub attack_rate: u8,
    pub decay1_rate: u8,
    pub decay_level: u8,
    pub decay2_rate: u8,
    pub release_rate: u8,
    pub rate_correction: u8,
    pub lfo_rate: u8,
    pub vibrato_depth: u8,
    pub am_depth: u8,
    pub damp: bool,
    pub pseudo_reverb: bool,
    pub lfo_reset: bool,
    pub level_direct: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SoundUnitSequenceEntry {
    pub command: u8,
    pub bound: u8,
    pub value: u8,
    pub speed: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundUnitData {
    pub use_sample: bool,
    pub switch_roles: bool,
    pub hardware_sequence: Vec<SoundUnitSequenceEntry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Es5506Data {
    pub filter_mode: u8,
    pub k1: u16,
    pub k2: u16,
    pub envelope_count: u16,
    pub left_volume_ramp: u8,
    pub right_volume_ramp: u8,
    pub k1_ramp: u8,
    pub k2_ramp: u8,
    pub k1_slow: u8,
    pub k2_slow: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SnesData {
    pub use_envelope: bool,
    pub gain_mode: u8,
    pub gain: u8,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub sustain_mode: u8,
    pub decay2: u8,
    pub release: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct X1_010Data {
    pub bank_slot: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeSampleMapEntry {
    pub note: u16,
    pub pitch: u8,
    pub delta: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NeSampleMap {
    pub use_note_map: bool,
    pub entries: Vec<NeSampleMapEntry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EsfmOperator {
    pub delay: u8,
    pub output_level: u8,
    pub mod_in: u8,
    pub left: bool,
    pub right: bool,
    pub fixed: bool,
    pub ct: u8,
    pub dt: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EsfmData {
    pub noise: u8,
    pub operators: [EsfmOperator; 4],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerNoiseData {
    pub octave: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sid2Data {
    pub volume: u8,
    pub mix_mode: u8,
    pub noise_mode: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sid3Filter {
    pub enabled: bool,
    pub init: bool,
    pub absolute_cutoff: bool,
    pub bind_cutoff_to_note: bool,
    pub bind_cutoff_to_note_dir: bool,
    pub bind_cutoff_on_note: bool,
    pub bind_resonance_to_note: bool,
    pub bind_resonance_to_note_dir: bool,
    pub bind_resonance_on_note: bool,
    pub cutoff: i16,
    pub resonance: u8,
    pub output_volume: u8,
    pub distortion_level: u8,
    pub mode: u8,
    pub filter_matrix: u8,
    pub bind_cutoff_to_note_strength: u8,
    pub bind_cutoff_to_note_center: u8,
    pub bind_resonance_to_note_strength: u8,
    pub bind_resonance_to_note_center: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sid3Data {
    pub duty_is_absolute: bool,
    pub noise_on: bool,
    pub pulse_on: bool,
    pub saw_on: bool,
    pub triangle_on: bool,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub sustain_rate: u8,
    pub release: u8,
    pub mix_mode: u8,
    pub duty: u16,
    pub phase_modulation: bool,
    pub special_wave_on: bool,
    pub one_bit_noise: bool,
    pub separate_noise_pitch: bool,
    pub do_wavetable: bool,
    pub reset_duty: bool,
    pub osc_sync: bool,
    pub ring_mod: bool,
    pub phase_mod_source: u8,
    pub ring_mod_source: u8,
    pub sync_source: u8,
    pub special_wave: u8,
    pub phase_inversion: u8,
    pub feedback: u8,
    pub filter_count: u8,
    pub filters: [Sid3Filter; 4],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KlattschData {
    pub transition: u8,
    pub voicing: u8,
    pub aspiration: u8,
    pub tilt: u8,
    pub effort: u8,
    pub vibrato: u8,
    pub tremolo: u8,
    pub gain: u8,
    pub bandwidth: u8,
    pub formant_shift: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstrumentAssetRef {
    pub index: u16,
    pub pointer: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownFeature {
    pub code: [u8; 2],
    pub data: Vec<u8>,
}

/// A parsed Furnace instrument.
#[derive(Debug, Clone, PartialEq)]
pub struct Instrument {
    pub format: InstrumentFormat,
    /// Format version used to interpret version-dependent fields. For legacy
    /// instruments this is the containing song/file version; for feature-based
    /// instruments it is the instrument block's own version.
    pub format_version: u16,
    /// The instrument block's embedded version field, when applicable.
    pub embedded_version: Option<u16>,
    pub kind: u16,
    pub name: String,
    pub fm: FmData,
    pub operators: [FmOperator; 4],
    pub game_boy: GameBoyData,
    pub c64: C64Data,
    pub amiga: AmigaData,
    pub standard: StandardData,
    pub operator_macros: [OperatorMacros; 4],
    pub opl_drums: OplDrumsData,
    pub namco163: Namco163Data,
    pub fds: FdsData,
    pub wave_synth: WaveSynthData,
    pub multipcm: MultiPcmData,
    pub sound_unit: SoundUnitData,
    pub es5506: Es5506Data,
    pub snes: SnesData,
    pub x1_010: X1_010Data,
    pub nes_sample_map: NeSampleMap,
    pub esfm: EsfmData,
    pub power_noise: PowerNoiseData,
    pub sid2: Sid2Data,
    pub sid3: Option<Sid3Data>,
    pub klattsch: KlattschData,
    /// Sample references embedded in `.fui` files (`SL`/`LS`).
    pub sample_refs: Vec<InstrumentAssetRef>,
    /// Wavetable references embedded in `.fui` files (`WL`/`LW`).
    pub wavetable_refs: Vec<InstrumentAssetRef>,
    pub unknown_features: Vec<UnknownFeature>,
}

impl Instrument {
    fn new(format: InstrumentFormat, format_version: u16, kind: u16) -> Self {
        Self {
            format,
            format_version,
            embedded_version: None,
            kind,
            name: String::new(),
            fm: FmData::default(),
            operators: std::array::from_fn(|_| FmOperator::default()),
            game_boy: GameBoyData::default(),
            c64: C64Data::default(),
            amiga: AmigaData::default(),
            standard: StandardData::default(),
            operator_macros: std::array::from_fn(|_| OperatorMacros::default()),
            opl_drums: OplDrumsData::default(),
            namco163: Namco163Data::default(),
            fds: FdsData::default(),
            wave_synth: WaveSynthData::default(),
            multipcm: MultiPcmData::default(),
            sound_unit: SoundUnitData::default(),
            es5506: Es5506Data::default(),
            snes: SnesData::default(),
            x1_010: X1_010Data::default(),
            nes_sample_map: NeSampleMap::default(),
            esfm: EsfmData::default(),
            power_noise: PowerNoiseData::default(),
            sid2: Sid2Data::default(),
            sid3: None,
            klattsch: KlattschData::default(),
            sample_refs: Vec::new(),
            wavetable_refs: Vec::new(),
            unknown_features: Vec::new(),
        }
    }

    pub fn default_instrument() -> Self {
        Self {
            format: InstrumentFormat::Legacy,
            format_version: 0,
            embedded_version: None,
            kind: 0,
            name: String::new(),
            fm: FmData::default(),
            operators: std::array::from_fn(|_| FmOperator::default()),
            game_boy: GameBoyData::default(),
            c64: C64Data::default(),
            amiga: AmigaData::default(),
            standard: StandardData::default(),
            operator_macros: std::array::from_fn(|_| OperatorMacros::default()),
            opl_drums: OplDrumsData::default(),
            namco163: Namco163Data::default(),
            fds: FdsData::default(),
            wave_synth: WaveSynthData::default(),
            multipcm: MultiPcmData::default(),
            sound_unit: SoundUnitData::default(),
            es5506: Es5506Data::default(),
            snes: SnesData::default(),
            x1_010: X1_010Data::default(),
            nes_sample_map: NeSampleMap::default(),
            esfm: EsfmData::default(),
            power_noise: PowerNoiseData::default(),
            sid2: Sid2Data::default(),
            sid3: None,
            klattsch: KlattschData::default(),
            sample_refs: Vec::new(),
            wavetable_refs: Vec::new(),
            unknown_features: Vec::new(),
        }
    }
}

impl Default for Instrument {
    fn default() -> Self {
        Self::default_instrument()
    }
}

fn read_macro_len(r: &mut Reader<'_>) -> Result<usize> {
    let value = r.read_i32()?;
    if value < 0 || value as usize > MAX_MACRO_LEN {
        return Err(Error::invalid(
            r.abs_pos().saturating_sub(4),
            format!("invalid macro length {value}"),
        ));
    }
    Ok(value as usize)
}

fn read_macro_i32_values(r: &mut Reader<'_>, len: usize) -> Result<Vec<i32>> {
    if len > MAX_MACRO_LEN {
        return Err(Error::invalid(r.abs_pos(), "macro length too large"));
    }
    let mut values = Vec::with_capacity(len.min(256));
    for _ in 0..len {
        values.push(r.read_i32()?);
    }
    Ok(values)
}

fn read_macro_u8_values(r: &mut Reader<'_>, len: usize) -> Result<Vec<i32>> {
    if len > MAX_MACRO_LEN {
        return Err(Error::invalid(r.abs_pos(), "macro length too large"));
    }
    let mut values = Vec::with_capacity(len.min(256));
    for _ in 0..len {
        values.push(r.read_u8()? as i32);
    }
    Ok(values)
}

fn read_macro_word_values(
    r: &mut Reader<'_>,
    len: usize,
    word_size: MacroWordSize,
) -> Result<Vec<i32>> {
    if len > MAX_MACRO_LEN {
        return Err(Error::invalid(r.abs_pos(), "macro length too large"));
    }
    let mut values = Vec::with_capacity(len.min(256));
    for _ in 0..len {
        let value = match word_size {
            MacroWordSize::Unsigned8 => r.read_u8()? as i32,
            MacroWordSize::Signed8 => r.read_i8()? as i32,
            MacroWordSize::Signed16 => r.read_i16()? as i32,
            MacroWordSize::Signed32 => r.read_i32()?,
        };
        values.push(value);
    }
    Ok(values)
}

fn apply_old_macro_header(
    macro_: &mut Macro,
    len: usize,
    loop_point: i32,
    release_point: i32,
    mode: u8,
    open: u8,
    values: Vec<i32>,
    word_size: MacroWordSize,
) {
    macro_.values = values;
    macro_.loop_point = loop_point;
    macro_.release_point = release_point;
    macro_.mode = mode;
    macro_.open = open;
    macro_.word_size = word_size;
    debug_assert_eq!(macro_.values.len(), len);
}

fn ensure_full_note_map(map: &mut Vec<NoteMapEntry>) {
    if map.len() == 180 {
        for (i, entry) in map.iter_mut().enumerate() {
            entry.key_note = i as u16;
        }
        return;
    }
    let old = std::mem::take(map);
    *map = (0..180)
        .map(|note| {
            old.iter()
                .find(|entry| entry.key_note == note as u16)
                .cloned()
                .unwrap_or(NoteMapEntry {
                    key_note: note as u16,
                    note: 0,
                    sample: 0,
                    dpcm_freq: 0,
                    dpcm_delta: 0,
                })
        })
        .collect();
}

fn clear_macro(macro_: &mut Macro) {
    macro_.values.clear();
    macro_.loop_point = 255;
    macro_.release_point = 255;
}

fn convert_old_arp_macro(macro_: &mut Macro) {
    macro_.mode = 0;
    for value in &mut macro_.values {
        *value ^= 0x4000_0000;
    }
    let len = macro_.values.len();
    let loop_point = macro_.loop_point;
    let release_point = macro_.release_point;
    if (loop_point >= len as i32 || (release_point > loop_point && release_point < len as i32))
        && len < 255
    {
        macro_.values.push(0);
    }
}

fn convert_old_tl_macro(macro_: &mut Macro) {
    let count = if macro_.open & 6 != 0 {
        2.min(macro_.values.len())
    } else {
        macro_.values.len()
    };
    for value in &mut macro_.values[..count] {
        *value ^= 0x7f;
    }
}

fn convert_c64_cutoff_macro(ins: &mut Instrument) {
    let mut alg = ins.standard.macros[MACRO_VOL].clone();
    alg.code = MACRO_ALG as u8;
    if !ins.c64.filter_macro_absolute {
        for value in &mut alg.values {
            *value = value.wrapping_neg();
        }
    }
    ins.standard.macros[MACRO_ALG] = alg;
    ins.standard.macros[MACRO_VOL] = Macro::new(MACRO_VOL as u8);
    ins.standard.macros[MACRO_VOL].open = 1;
}

fn convert_c64_special_macro(ins: &mut Instrument) {
    let max_len = ins.standard.macros[MACRO_EX3]
        .values
        .len()
        .max(ins.standard.macros[MACRO_EX4].values.len());

    if ins.standard.macros[MACRO_EX4].open & 6 != 0 {
        return;
    }

    for value in &mut ins.standard.macros[MACRO_EX4].values {
        *value = if *value & 1 != 0 { 9 } else { 1 };
    }

    if !ins.standard.macros[MACRO_EX3].values.is_empty()
        && ins.standard.macros[MACRO_EX3].open & 6 == 0
    {
        let ex3_len = ins.standard.macros[MACRO_EX3].values.len();
        let ex4_len = ins.standard.macros[MACRO_EX4].values.len();
        ins.standard.macros[MACRO_EX4].values.resize(max_len, 0);
        if ex4_len > 0 && ex4_len < max_len {
            let fill = ins.standard.macros[MACRO_EX3].values[ex4_len - 1];
            for value in &mut ins.standard.macros[MACRO_EX4].values[ex4_len..max_len] {
                *value = fill;
            }
        } else {
            for value in &mut ins.standard.macros[MACRO_EX4].values[..max_len] {
                *value = 1;
            }
        }
        for i in 0..max_len {
            let ex3_value = if i >= ex3_len {
                ins.standard.macros[MACRO_EX3].values[ex3_len - 1]
            } else {
                ins.standard.macros[MACRO_EX3].values[i]
            };
            ins.standard.macros[MACRO_EX4].values[i] |= (ex3_value & 3) << 1;
        }
    } else {
        ins.standard.macros[MACRO_EX4].values.resize(max_len, 0);
    }

    ins.standard.macros[MACRO_EX3] = Macro::new(MACRO_EX3 as u8);
}

fn convert_macro_old_adsr_lfo(macro_: &mut Macro) {
    if macro_.open & 2 == 0 && macro_.open & 4 == 0 {
        return;
    }
    let original_len = macro_.values.len();
    let work_len = original_len.max(13);
    macro_.values.resize(work_len, 0);
    let val = &mut macro_.values;

    if ((macro_.open & 2 != 0) || (macro_.open & 4 != 0)) && val[0] >= val[1] {
        val[0] = (val[1] as i64 + ((255 + (val[0] as i64 - val[1] as i64) * 255) >> 8)) as i32;
    }

    let bottom = val[0] as i64;
    let top = val[1] as i64;
    let actual_range = (top - bottom).abs();
    let range = actual_range << 8;
    if macro_.open & 2 != 0 {
        val[2] = ((val[2] as i64 * range) / 255) as i32;
        val[4] = ((val[4] as i64 * range) / 255) as i32;
        val[7] = ((val[7] as i64 * range) / 255) as i32;
        val[8] = ((val[8] as i64 * range) / 255) as i32;
        val[5] = (bottom + (((top - bottom) * val[5] as i64) / 255)) as i32;
    } else if macro_.open & 4 != 0 {
        match val[12] & 3 {
            0 => val[11] = ((actual_range * val[11] as i64) >> 1) as i32,
            1 => val[11] = ((actual_range * val[11] as i64) >> 2) as i32,
            2 => val[11] = val[11].wrapping_shl(6),
            _ => {}
        }
    }
    macro_.values.truncate(original_len);
}

fn convert_old_adsr_lfo(ins: &mut Instrument) {
    for macro_ in &mut ins.standard.macros {
        convert_macro_old_adsr_lfo(macro_);
    }
    for op in &mut ins.operator_macros {
        for macro_ in &mut op.macros {
            convert_macro_old_adsr_lfo(macro_);
        }
    }
}

/// Parses an `INST` block payload (the bytes following `INST` and its 32-bit
/// size field). `version` is the containing song/file version used for layout
/// decisions, matching Furnace's reader.
pub(crate) fn parse_legacy_instrument(
    payload: &[u8],
    base: usize,
    version: u16,
) -> Result<Instrument> {
    let mut r = Reader::new_at(payload, base);
    let embedded_version = r.read_u16()?;
    let kind = r.read_u8()? as u16;
    r.read_u8()?; // reserved
    let mut ins = Instrument::new(InstrumentFormat::Legacy, version, kind);
    ins.embedded_version = Some(embedded_version);
    ins.name = r.read_string()?;

    // FM base data (always present, even for non-FM instruments).
    ins.fm.algorithm = r.read_u8()?;
    ins.fm.feedback = r.read_u8()?;
    ins.fm.fms = r.read_u8()?;
    ins.fm.ams = r.read_u8()?;
    ins.fm.operator_count = r.read_u8()?;
    let opll = r.read_u8()?;
    if version >= 60 {
        ins.fm.opll_preset = opll;
    }
    r.read_u8()?; // reserved
    r.read_u8()?; // reserved

    // Four FM operators, always stored.
    for op in &mut ins.operators {
        op.am = r.read_u8()?;
        op.ar = r.read_u8()?;
        op.dr = r.read_u8()?;
        op.mult = r.read_u8()?;
        op.rr = r.read_u8()?;
        op.sl = r.read_u8()?;
        op.tl = r.read_u8()?;
        op.dt2 = r.read_u8()?;
        op.rs = r.read_u8()?;
        op.dt = r.read_u8()?;
        op.d2r = r.read_u8()?;
        op.ssg_env = r.read_u8()?;
        op.dam = r.read_u8()?;
        op.dvb = r.read_u8()?;
        op.egt = r.read_u8()?;
        op.ksl = r.read_u8()?;
        op.sus = r.read_u8()?;
        op.vib = r.read_u8()?;
        op.ws = r.read_u8()?;
        op.ksr = r.read_u8()?;
        let enabled = r.read_u8()?;
        op.enabled = version >= 114 && enabled != 0;
        let kvs = r.read_u8()?;
        op.kvs_mode = if version >= 115 { kvs } else { 2 };
        r.skip(10)?; // reserved
    }

    // Game Boy data.
    ins.game_boy.volume = r.read_u8()?;
    ins.game_boy.direction = r.read_u8()?;
    ins.game_boy.length = r.read_u8()?;
    let gb_sound_length = r.read_u8()?;
    if gb_sound_length >= 64 {
        ins.game_boy.sound_length = 255;
        ins.game_boy.sound_length_infinite = true;
    } else {
        ins.game_boy.sound_length = gb_sound_length;
        ins.game_boy.sound_length_infinite = false;
    }

    // C64 data.
    ins.c64.triangle = r.read_u8()? != 0;
    ins.c64.saw = r.read_u8()? != 0;
    ins.c64.pulse = r.read_u8()? != 0;
    ins.c64.noise = r.read_u8()? != 0;
    ins.c64.attack = r.read_u8()?;
    ins.c64.decay = r.read_u8()?;
    ins.c64.sustain = r.read_u8()?;
    ins.c64.release = r.read_u8()?;
    ins.c64.duty = r.read_u16()?;
    ins.c64.ring_mod = r.read_u8()? != 0;
    ins.c64.osc_sync = r.read_u8()? != 0;
    ins.c64.to_filter = r.read_u8()? != 0;
    ins.c64.init_filter = r.read_u8()? != 0;
    let vol_is_cutoff = r.read_u8()? != 0;
    ins.c64.volume_macro_is_cutoff = vol_is_cutoff;
    ins.c64.resonance = r.read_u8()?;
    ins.c64.low_pass = r.read_u8()? != 0;
    ins.c64.band_pass = r.read_u8()? != 0;
    ins.c64.high_pass = r.read_u8()? != 0;
    ins.c64.channel3_off = r.read_u8()? != 0;
    ins.c64.cutoff = r.read_u16()?;
    ins.c64.duty_macro_absolute = r.read_u8()? != 0;
    ins.c64.filter_macro_absolute = r.read_u8()? != 0;

    // Amiga data.
    ins.amiga.initial_sample = r.read_i16()?;
    let amiga_mode = r.read_u8()?;
    let amiga_wave_len = r.read_u8()?;
    ins.amiga.mode = amiga_mode;
    if version >= 82 {
        ins.amiga.use_wave = amiga_mode != 0;
        ins.amiga.wavetable_length = amiga_wave_len;
    }
    r.skip(12)?; // reserved

    // Standard macro headers.
    let mut lens = [0usize; STANDARD_MACRO_COUNT];
    let mut loops = [255i32; STANDARD_MACRO_COUNT];
    let mut releases = [255i32; STANDARD_MACRO_COUNT];
    let mut opens = [0u8; STANDARD_MACRO_COUNT];
    let mut modes = [0u8; STANDARD_MACRO_COUNT];
    opens[MACRO_VOL] = 1;

    for slot in lens.iter_mut().take(4) {
        *slot = read_macro_len(&mut r)?;
    }
    if version >= 17 {
        for slot in lens.iter_mut().take(8).skip(4) {
            *slot = read_macro_len(&mut r)?;
        }
    }
    for slot in loops.iter_mut().take(4) {
        *slot = r.read_i32()?;
    }
    if version >= 17 {
        for slot in loops.iter_mut().take(8).skip(4) {
            *slot = r.read_i32()?;
        }
    }
    modes[MACRO_ARP] = r.read_u8()?;
    let old_vol_height = r.read_u8()?;
    let old_duty_height = r.read_u8()?;
    r.read_u8()?; // old wave height

    let mut values: [Vec<i32>; STANDARD_MACRO_COUNT] = std::array::from_fn(|_| Vec::new());
    for code in 0..4 {
        values[code] = read_macro_i32_values(&mut r, lens[code])?;
    }
    if version >= 17 {
        for code in 4..8 {
            values[code] = read_macro_i32_values(&mut r, lens[code])?;
        }
    }

    // Type inference for very old instruments happens after reading the
    // first batch of macro values, but it only depends on these heights and
    // no later conversion applies to versions older than 31.
    if version < 17 && ins.kind == 0 {
        if old_vol_height == 31 {
            ins.kind = 5; // PCE
        }
        if old_duty_height == 31 {
            ins.kind = 6; // AY
        }
    }

    // Pending operator macro headers (20 possible codes per operator).
    let mut op_lens = [[0usize; OPERATOR_MACRO_COUNT]; 4];
    let mut op_loops = [[255i32; OPERATOR_MACRO_COUNT]; 4];
    let mut op_releases = [[255i32; OPERATOR_MACRO_COUNT]; 4];
    let mut op_opens = [[0u8; OPERATOR_MACRO_COUNT]; 4];
    for op_opens_row in &mut op_opens {
        op_opens_row[OP_MACRO_TL] = 1;
    }

    if version >= 29 {
        for code in 8..12 {
            lens[code] = read_macro_len(&mut r)?;
        }
        for slot in loops.iter_mut().take(12).skip(8) {
            *slot = r.read_i32()?;
        }
        for slot in opens.iter_mut().take(12) {
            *slot = r.read_u8()?;
        }
        for code in 8..12 {
            values[code] = read_macro_i32_values(&mut r, lens[code])?;
        }

        for op in 0..4 {
            for code in 0..12 {
                op_lens[op][code] = read_macro_len(&mut r)?;
            }
            for code in 0..12 {
                op_loops[op][code] = r.read_i32()?;
            }
            for code in 0..12 {
                op_opens[op][code] = r.read_u8()?;
            }
        }
        for op in 0..4 {
            for code in 0..12 {
                let vals = read_macro_u8_values(&mut r, op_lens[op][code])?;
                apply_old_macro_header(
                    &mut ins.operator_macros[op].macros[code],
                    op_lens[op][code],
                    op_loops[op][code],
                    op_releases[op][code],
                    0,
                    op_opens[op][code],
                    vals,
                    MacroWordSize::Unsigned8,
                );
            }
        }
    }

    if version >= 44 {
        for code in 0..12 {
            releases[code] = r.read_i32()?;
        }
        for op in 0..4 {
            for code in 0..12 {
                op_releases[op][code] = r.read_i32()?;
                ins.operator_macros[op].macros[code].release_point = op_releases[op][code];
            }
        }
    }

    if version >= 61 {
        for op in 0..4 {
            for code in 12..20 {
                op_lens[op][code] = read_macro_len(&mut r)?;
            }
            for code in 12..20 {
                op_loops[op][code] = r.read_i32()?;
            }
            for code in 12..20 {
                op_releases[op][code] = r.read_i32()?;
            }
            for code in 12..20 {
                op_opens[op][code] = r.read_u8()?;
            }
        }
        for op in 0..4 {
            for code in 12..20 {
                let vals = read_macro_u8_values(&mut r, op_lens[op][code])?;
                apply_old_macro_header(
                    &mut ins.operator_macros[op].macros[code],
                    op_lens[op][code],
                    op_loops[op][code],
                    op_releases[op][code],
                    0,
                    op_opens[op][code],
                    vals,
                    MacroWordSize::Unsigned8,
                );
            }
        }
    }

    // OPL drums mode data.
    if version >= 63 {
        ins.fm.fixed_drums = r.read_u8()? != 0;
        r.read_u8()?; // reserved
        ins.fm.kick_freq = r.read_u16()?;
        ins.fm.snare_hat_freq = r.read_u16()?;
        ins.fm.tom_top_freq = r.read_u16()?;
        ins.opl_drums = OplDrumsData {
            fixed_frequency_mode: ins.fm.fixed_drums,
            kick_frequency: ins.fm.kick_freq,
            snare_hat_frequency: ins.fm.snare_hat_freq,
            tom_top_frequency: ins.fm.tom_top_freq,
        };
    }

    // Sample instrument extra data: note map.
    if version >= 67 {
        ins.amiga.use_note_map = r.read_u8()? != 0;
        if ins.amiga.use_note_map {
            ensure_full_note_map(&mut ins.amiga.note_map);
            for note in 60..180 {
                ins.amiga.note_map[note].note = r.read_i32()?;
            }
            for note in 60..180 {
                ins.amiga.note_map[note].sample = r.read_i16()?;
            }
            if version < 152 {
                for note in 0..180 {
                    ins.amiga.note_map[note].note = note as i32;
                }
            }
        }
    }

    // Namco 163 data.
    if version >= 73 {
        ins.namco163.wave = r.read_u32()?;
        ins.namco163.wave_position = r.read_u8()?;
        ins.namco163.wave_length = r.read_u8()?;
        ins.namco163.wave_mode = r.read_u8()?;
        r.read_u8()?; // reserved
    }

    // Even more macros.
    if version >= 76 {
        for code in 12..20 {
            lens[code] = read_macro_len(&mut r)?;
        }
        for slot in loops.iter_mut().take(20).skip(12) {
            *slot = r.read_i32()?;
        }
        for slot in releases.iter_mut().take(20).skip(12) {
            *slot = r.read_i32()?;
        }
        for slot in opens.iter_mut().take(20).skip(12) {
            *slot = r.read_u8()?;
        }
        for code in 12..20 {
            values[code] = read_macro_i32_values(&mut r, lens[code])?;
        }

        // FDS data (same version gate).
        ins.fds.modulation_speed = r.read_u32()?;
        ins.fds.modulation_depth = r.read_u32()?;
        ins.fds.init_mod_table_with_first_wave = r.read_u8()? != 0;
        r.skip(3)?; // reserved
        let table = r.read_array::<32>()?;
        ins.fds.modulation_table = table;
    }

    // OPZ extra data.
    if version >= 77 {
        let fms2 = r.read_u8()?;
        let ams2 = r.read_u8()?;
        ins.fm.opz_fms2 = Some(fms2);
        ins.fm.opz_ams2 = Some(ams2);
        // Attempt to convert by selecting the greatest sensitivity.
        if fms2 > ins.fm.fms {
            ins.fm.fms = fms2;
            ins.fm.fms_lfo = true;
        }
        if ams2 > ins.fm.ams {
            ins.fm.ams = ams2;
            ins.fm.ams_lfo = true;
        }
    }

    // Wavetable synth data.
    if version >= 79 {
        ins.wave_synth.first_wave = r.read_u32()?;
        ins.wave_synth.second_wave = r.read_u32()?;
        ins.wave_synth.rate_divider = r.read_u8()?;
        ins.wave_synth.effect = r.read_u8()?;
        ins.wave_synth.enabled = r.read_u8()? != 0;
        ins.wave_synth.global = r.read_u8()? != 0;
        ins.wave_synth.speed = r.read_u8()?;
        ins.wave_synth.param1 = r.read_u8()?;
        ins.wave_synth.param2 = r.read_u8()?;
        ins.wave_synth.param3 = r.read_u8()?;
        ins.wave_synth.param4 = r.read_u8()?;
    }

    // Additional macro mode flags.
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
            modes[code] = r.read_u8()?;
        }
    }

    // Extra C64 data.
    if version >= 89 {
        ins.c64.no_test = r.read_u8()? != 0;
    }

    // MultiPCM data.
    if version >= 93 {
        ins.multipcm = MultiPcmData {
            attack_rate: r.read_u8()?,
            decay1_rate: r.read_u8()?,
            decay_level: r.read_u8()?,
            decay2_rate: r.read_u8()?,
            release_rate: r.read_u8()?,
            rate_correction: r.read_u8()?,
            lfo_rate: r.read_u8()?,
            vibrato_depth: r.read_u8()?,
            am_depth: r.read_u8()?,
            ..Default::default()
        };
        r.skip(23)?; // reserved
    }

    // Sound Unit data.
    if version >= 104 {
        ins.sound_unit.use_sample = r.read_u8()? != 0;
        ins.amiga.use_sample = ins.sound_unit.use_sample;
        ins.sound_unit.switch_roles = r.read_u8()? != 0;
    }

    // Game Boy envelope sequence.
    if version >= 105 {
        let len = r.read_u8()? as usize;
        ins.game_boy.hardware_sequence = Vec::with_capacity(len.min(256));
        for _ in 0..len {
            let command = r.read_u8()?;
            let data = r.read_u16()?;
            ins.game_boy
                .hardware_sequence
                .push(GameBoySequenceEntry { command, data });
        }
    }

    // Game Boy extra flags.
    if version >= 106 {
        ins.game_boy.software_envelope = r.read_u8()? != 0;
        ins.game_boy.always_init_envelope = r.read_u8()? != 0;
    }

    // ES5506 data.
    if version >= 107 {
        ins.es5506 = Es5506Data {
            filter_mode: r.read_u8()?,
            k1: r.read_u16()?,
            k2: r.read_u16()?,
            envelope_count: r.read_u16()?,
            left_volume_ramp: r.read_u8()?,
            right_volume_ramp: r.read_u8()?,
            k1_ramp: r.read_u8()?,
            k2_ramp: r.read_u8()?,
            k1_slow: r.read_u8()?,
            k2_slow: r.read_u8()?,
        };
    }

    // SNES data.
    if version >= 109 {
        ins.snes.use_envelope = r.read_u8()? != 0;
        if version < 118 {
            r.read_u8()?;
            r.read_u8()?;
        } else {
            ins.snes.gain_mode = r.read_u8()?;
            ins.snes.gain = r.read_u8()?;
        }
        ins.snes.attack = r.read_u8()?;
        ins.snes.decay = r.read_u8()?;
        let sustain_raw = r.read_u8()?;
        ins.snes.sustain = sustain_raw & 7;
        ins.snes.sustain_mode = if sustain_raw & 8 != 0 { 1 } else { 0 };
        ins.snes.release = r.read_u8()?;
    }

    // Macro speeds and delays (standard + operator macros).
    if version >= 111 {
        for code in 0..20 {
            ins.standard.macros[code].speed = r.read_u8()?;
        }
        for code in 0..20 {
            ins.standard.macros[code].delay = r.read_u8()?;
        }
        for op in 0..4 {
            for code in 0..20 {
                ins.operator_macros[op].macros[code].speed = r.read_u8()?;
            }
            for code in 0..20 {
                ins.operator_macros[op].macros[code].delay = r.read_u8()?;
            }
        }
    }

    // Commit standard macros that were read earlier.
    for code in 0..STANDARD_MACRO_COUNT {
        let vals = std::mem::take(&mut values[code]);
        apply_old_macro_header(
            &mut ins.standard.macros[code],
            lens[code],
            loops[code],
            releases[code],
            modes[code],
            opens[code],
            vals,
            MacroWordSize::Signed32,
        );
    }

    // Old format conversions, in the same order as Furnace's reader.
    if version < 31 && ins.standard.macros[MACRO_ARP].mode == 0 {
        for value in &mut ins.standard.macros[MACRO_ARP].values {
            *value -= 12;
        }
    }
    if ins.kind == 3 && version < 87 {
        if ins.c64.volume_macro_is_cutoff && !ins.c64.filter_macro_absolute {
            for value in &mut ins.standard.macros[MACRO_VOL].values {
                *value -= 18;
            }
        }
        if !ins.c64.duty_macro_absolute {
            for value in &mut ins.standard.macros[MACRO_DUTY].values {
                *value -= 12;
            }
        }
    }
    if version < 193 && (ins.kind == 6 || ins.kind == 7) {
        for value in &mut ins.standard.macros[MACRO_WAVE].values {
            *value += 1;
        }
    }

    if version < 63 && ins.kind == 5 {
        clear_macro(&mut ins.standard.macros[MACRO_DUTY]);
    }
    if version < 70 && ins.kind == 13 {
        clear_macro(&mut ins.standard.macros[MACRO_WAVE]);
    }

    if version < 112 && ins.standard.macros[MACRO_ARP].mode != 0 {
        convert_old_arp_macro(&mut ins.standard.macros[MACRO_ARP]);
    }

    if version < 167 {
        for op in 0..4 {
            let tl = &mut ins.operator_macros[op].macros[OP_MACRO_TL];
            convert_old_tl_macro(tl);
        }
    }

    if ins.kind == 3 {
        if vol_is_cutoff && version < 187 {
            convert_c64_cutoff_macro(&mut ins);
        }
        if version < 187 {
            convert_c64_special_macro(&mut ins);
        }
    }

    if version < 245 {
        convert_old_adsr_lfo(&mut ins);
    }

    if version < 250 && (ins.kind == 33 || ins.kind == 19) {
        for op in &mut ins.operators {
            op.ksr = 0;
        }
    }

    Ok(ins)
}

/// Parses a feature-based instrument payload starting at its 16-bit format
/// version field (i.e. immediately after `INS2` + size, or after `FINS`).
pub(crate) fn parse_new_instrument(payload: &[u8], base: usize) -> Result<Instrument> {
    parse_new_instrument_inner(payload, base, None)
}

/// Parses a feature-based instrument using a version supplied by the container
/// (matching Furnace's `.fur` loader, which uses the song version rather than
/// the instrument's embedded version).
pub(crate) fn parse_new_instrument_with_version(
    payload: &[u8],
    base: usize,
    version: u16,
) -> Result<Instrument> {
    parse_new_instrument_inner(payload, base, Some(version))
}

fn parse_new_instrument_inner(
    payload: &[u8],
    base: usize,
    version_override: Option<u16>,
) -> Result<Instrument> {
    let mut r = Reader::new_at(payload, base);
    let embedded_version = r.read_u16()?;
    let kind = r.read_u16()?;
    let version = version_override.unwrap_or(embedded_version);
    let mut ins = Instrument::new(InstrumentFormat::FeatureBased, version, kind);
    ins.embedded_version = Some(embedded_version);

    while r.remaining() > 0 {
        let code = r.read_array::<2>()?;
        if &code == b"EN" {
            break;
        }
        let len = r.read_u16()? as usize;
        let mut feature = r.read_sub_reader(len)?;
        parse_feature(&mut ins, code, &mut feature, version)?;
    }

    // Post-processing conversions, in the same order as Furnace.
    if ins.kind == 3 {
        if ins.c64.volume_macro_is_cutoff && version < 187 {
            convert_c64_cutoff_macro(&mut ins);
        }
        if version < 187 {
            convert_c64_special_macro(&mut ins);
        }
    }
    if version < 245 {
        convert_old_adsr_lfo(&mut ins);
    }
    if version < 250 && (ins.kind == 33 || ins.kind == 19) {
        for op in &mut ins.operators {
            op.ksr = 0;
        }
    }

    Ok(ins)
}

fn parse_feature(
    ins: &mut Instrument,
    code: [u8; 2],
    r: &mut Reader<'_>,
    version: u16,
) -> Result<()> {
    match &code {
        b"NA" => ins.name = r.read_string()?,
        b"FM" => parse_feature_fm(ins, r, version)?,
        b"MA" => {
            parse_macro_table(&mut ins.standard.macros, r, false, version)?;
            if version < 193 && (ins.kind == 6 || ins.kind == 7) {
                for value in &mut ins.standard.macros[MACRO_WAVE].values {
                    *value += 1;
                }
            }
        }
        b"O1" => parse_macro_table(&mut ins.operator_macros[0].macros, r, true, version)?,
        b"O2" => parse_macro_table(&mut ins.operator_macros[1].macros, r, true, version)?,
        b"O3" => parse_macro_table(&mut ins.operator_macros[2].macros, r, true, version)?,
        b"O4" => parse_macro_table(&mut ins.operator_macros[3].macros, r, true, version)?,
        b"64" => parse_feature_c64(ins, r, version)?,
        b"GB" => parse_feature_gb(ins, r, version)?,
        b"SM" => parse_feature_sm(ins, r, version)?,
        b"LD" => {
            ins.fm.fixed_drums = r.read_u8()? != 0;
            ins.fm.kick_freq = r.read_u16()?;
            ins.fm.snare_hat_freq = r.read_u16()?;
            ins.fm.tom_top_freq = r.read_u16()?;
            ins.opl_drums = OplDrumsData {
                fixed_frequency_mode: ins.fm.fixed_drums,
                kick_frequency: ins.fm.kick_freq,
                snare_hat_frequency: ins.fm.snare_hat_freq,
                tom_top_frequency: ins.fm.tom_top_freq,
            };
        }
        b"SN" => parse_feature_snes(ins, r, version)?,
        b"N1" => parse_feature_n163(ins, r, version)?,
        b"FD" => {
            ins.fds.modulation_speed = r.read_u32()?;
            ins.fds.modulation_depth = r.read_u32()?;
            ins.fds.init_mod_table_with_first_wave = r.read_u8()? != 0;
            ins.fds.modulation_table = r.read_array::<32>()?;
        }
        b"WS" => {
            ins.wave_synth.first_wave = r.read_u32()?;
            ins.wave_synth.second_wave = r.read_u32()?;
            ins.wave_synth.rate_divider = r.read_u8()?;
            ins.wave_synth.effect = r.read_u8()?;
            ins.wave_synth.enabled = r.read_u8()? != 0;
            ins.wave_synth.global = r.read_u8()? != 0;
            ins.wave_synth.speed = r.read_u8()?;
            ins.wave_synth.param1 = r.read_u8()?;
            ins.wave_synth.param2 = r.read_u8()?;
            ins.wave_synth.param3 = r.read_u8()?;
            ins.wave_synth.param4 = r.read_u8()?;
        }
        b"SL" => parse_asset_list(r, &mut ins.sample_refs, false)?,
        b"WL" => parse_asset_list(r, &mut ins.wavetable_refs, false)?,
        b"LS" => parse_asset_list(r, &mut ins.sample_refs, true)?,
        b"LW" => parse_asset_list(r, &mut ins.wavetable_refs, true)?,
        b"MP" => parse_feature_mp(ins, r, version)?,
        b"SU" => parse_feature_su(ins, r, version)?,
        b"ES" => {
            ins.es5506 = Es5506Data {
                filter_mode: r.read_u8()?,
                k1: r.read_u16()?,
                k2: r.read_u16()?,
                envelope_count: r.read_u16()?,
                left_volume_ramp: r.read_u8()?,
                right_volume_ramp: r.read_u8()?,
                k1_ramp: r.read_u8()?,
                k2_ramp: r.read_u8()?,
                k1_slow: r.read_u8()?,
                k2_slow: r.read_u8()?,
            };
        }
        b"X1" => ins.x1_010.bank_slot = r.read_u32()?,
        b"NE" => parse_feature_ne(ins, r, version)?,
        b"EF" => parse_feature_ef(ins, r, version)?,
        b"PN" => ins.power_noise.octave = r.read_u8()?,
        b"S2" => {
            let next = r.read_u8()?;
            ins.sid2 = Sid2Data {
                volume: next & 0x0f,
                mix_mode: (next >> 4) & 3,
                noise_mode: (next >> 6) & 3,
            };
        }
        b"S3" => parse_feature_s3(ins, r, version)?,
        b"KT" => {
            let mut data = [0u8; 10];
            let available = r.remaining().min(10);
            let bytes = r.read_bytes(available)?;
            data[..available].copy_from_slice(bytes);
            ins.klattsch = KlattschData {
                transition: data[0],
                voicing: data[1],
                aspiration: data[2],
                tilt: data[3],
                effort: data[4],
                vibrato: data[5],
                tremolo: data[6],
                gain: data[7],
                bandwidth: data[8],
                formant_shift: data[9],
            };
        }
        _ => {
            let data = r.read_bytes(r.remaining())?.to_vec();
            ins.unknown_features.push(UnknownFeature { code, data });
        }
    }
    Ok(())
}

fn parse_feature_fm(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    let flags = r.read_u8()?;
    for (i, op) in ins.operators.iter_mut().enumerate() {
        op.enabled = flags & (0x10 << i) != 0;
    }
    let parsed_op_count = flags & 0x0f;
    if parsed_op_count > 4 {
        return Err(Error::invalid(
            r.abs_pos().saturating_sub(1),
            format!("invalid FM operator count {parsed_op_count}"),
        ));
    }

    let next = r.read_u8()?;
    ins.fm.algorithm = (next >> 4) & 7;
    ins.fm.feedback = next & 7;

    let next = r.read_u8()?;
    let fms2 = (next >> 5) & 7;
    ins.fm.ams = (next >> 3) & 3;
    ins.fm.fms = next & 7;

    let next = r.read_u8()?;
    let ams2 = (next >> 6) & 3;
    ins.fm.operator_count = if next & 0x20 != 0 { 4 } else { 2 };
    ins.fm.opll_preset = next & 0x1f;

    if version >= 251 {
        ins.fm.trem_lfo = fms2 & 1 != 0;
        ins.fm.fms_lfo = ams2 & 2 != 0;
        ins.fm.ams_lfo = ams2 & 1 != 0;
    } else {
        if fms2 > ins.fm.fms {
            ins.fm.fms = fms2;
            ins.fm.fms_lfo = true;
        }
        if ams2 > ins.fm.ams {
            ins.fm.ams = ams2;
            ins.fm.ams_lfo = true;
        }
    }

    if version >= 224 {
        ins.fm.block = r.read_u8()? & 0x0f;
    }

    for op in ins.operators.iter_mut().take(parsed_op_count as usize) {
        let next = r.read_u8()?;
        op.ksr = next >> 7;
        op.dt = (next >> 4) & 7;
        op.mult = next & 15;

        let next = r.read_u8()?;
        op.sus = next >> 7;
        op.tl = next & 0x7f;

        let next = r.read_u8()?;
        op.rs = (next >> 6) & 3;
        op.vib = (next >> 5) & 1;
        op.ar = next & 0x1f;

        let next = r.read_u8()?;
        op.am = next >> 7;
        op.ksl = (next >> 5) & 3;
        op.dr = next & 0x1f;

        let next = r.read_u8()?;
        op.egt = next >> 7;
        op.kvs_mode = (next >> 5) & 3;
        op.d2r = next & 0x1f;

        let next = r.read_u8()?;
        op.sl = (next >> 4) & 15;
        op.rr = next & 15;

        let next = r.read_u8()?;
        op.dvb = (next >> 4) & 15;
        op.ssg_env = next & 15;

        let next = r.read_u8()?;
        op.dam = (next >> 5) & 7;
        op.dt2 = (next >> 3) & 3;
        op.ws = next & 7;
    }
    Ok(())
}

fn parse_macro_table(
    macros: &mut [Macro],
    r: &mut Reader<'_>,
    operator_table: bool,
    version: u16,
) -> Result<()> {
    let header_len = r.read_u16()? as usize;
    if header_len == 0 {
        return Ok(());
    }

    while r.remaining() > 0 {
        let record_start = r.pos();
        let code = r.read_u8()?;
        if code == 255 {
            break;
        }
        let record_end = record_start
            .checked_add(header_len)
            .ok_or_else(|| Error::invalid(r.abs_pos(), "macro header length overflow"))?;
        if record_end > r.len() {
            return Err(Error::invalid(
                r.abs_pos(),
                "macro header extends past feature payload",
            ));
        }

        let len = r.read_u8()? as usize;
        let loop_point = r.read_u8()? as i32;
        let release_point = r.read_u8()? as i32;
        let mode = r.read_u8()?;
        let format = r.read_u8()?;
        let open = if operator_table {
            format & 7
        } else {
            format & 0x0f
        };
        let word_size = MacroWordSize::from_bits(format >> 6);
        let delay = r.read_u8()?;
        let speed = r.read_u8()?;

        if r.pos() > record_end {
            return Err(Error::invalid(
                r.abs_pos(),
                "macro header fields exceed declared header length",
            ));
        }
        r.seek(record_end)?;

        let values = read_macro_word_values(r, len, word_size)?;

        if let Some(target) = macros.get_mut(code as usize) {
            target.values = values;
            target.loop_point = loop_point;
            target.release_point = release_point;
            target.mode = mode;
            target.open = open;
            target.delay = delay;
            target.speed = speed;
            target.word_size = word_size;
            if operator_table && code == OP_MACRO_TL as u8 && version < 167 {
                convert_old_tl_macro(target);
            }
        }
    }
    Ok(())
}

fn parse_feature_c64(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    let flags1 = r.read_u8()?;
    ins.c64.duty_macro_absolute = flags1 & 0x80 != 0;
    ins.c64.init_filter = flags1 & 0x40 != 0;
    ins.c64.volume_macro_is_cutoff = flags1 & 0x20 != 0;
    ins.c64.to_filter = flags1 & 0x10 != 0;
    ins.c64.noise = flags1 & 0x08 != 0;
    ins.c64.pulse = flags1 & 0x04 != 0;
    ins.c64.saw = flags1 & 0x02 != 0;
    ins.c64.triangle = flags1 & 0x01 != 0;

    let flags2 = r.read_u8()?;
    ins.c64.osc_sync = flags2 & 0x80 != 0;
    ins.c64.ring_mod = flags2 & 0x40 != 0;
    ins.c64.no_test = flags2 & 0x20 != 0;
    ins.c64.filter_macro_absolute = flags2 & 0x10 != 0;
    ins.c64.channel3_off = flags2 & 0x08 != 0;
    ins.c64.band_pass = flags2 & 0x04 != 0;
    ins.c64.high_pass = flags2 & 0x02 != 0;
    ins.c64.low_pass = flags2 & 0x01 != 0;

    let ad = r.read_u8()?;
    ins.c64.attack = (ad >> 4) & 15;
    ins.c64.decay = ad & 15;
    let sr = r.read_u8()?;
    ins.c64.sustain = (sr >> 4) & 15;
    ins.c64.release = sr & 15;

    ins.c64.duty = r.read_u16()? & 0x0fff;
    let cr = r.read_u16()?;
    ins.c64.cutoff = cr & 0x0fff;
    ins.c64.resonance = (cr >> 12) as u8;

    if version >= 199 {
        let next = r.read_u8()?;
        ins.c64.resonance |= (next & 0x0f) << 4;
        if version >= 222 {
            ins.c64.reset_duty = next & 0x10 != 0;
        }
    }
    Ok(())
}

fn parse_feature_gb(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    let env = r.read_u8()?;
    ins.game_boy.length = (env >> 5) & 7;
    ins.game_boy.direction = if env & 0x10 != 0 { 1 } else { 0 };
    ins.game_boy.volume = env & 15;
    ins.game_boy.sound_length = r.read_u8()?;
    let flags = r.read_u8()?;
    if version >= 259 {
        ins.game_boy.sound_length_infinite = flags & 8 != 0;
    } else if ins.game_boy.sound_length >= 64 {
        ins.game_boy.sound_length = 255;
        ins.game_boy.sound_length_infinite = true;
    } else {
        ins.game_boy.sound_length_infinite = false;
    }
    if version >= 196 {
        ins.game_boy.double_wave = flags & 4 != 0;
    }
    ins.game_boy.always_init_envelope = flags & 2 != 0;
    ins.game_boy.software_envelope = flags & 1 != 0;

    let len = r.read_u8()? as usize;
    ins.game_boy.hardware_sequence = Vec::with_capacity(len.min(256));
    for _ in 0..len {
        let command = r.read_u8()?;
        let data = r.read_u16()?;
        ins.game_boy
            .hardware_sequence
            .push(GameBoySequenceEntry { command, data });
    }
    Ok(())
}

fn parse_feature_sm(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    ins.amiga.initial_sample = r.read_i16()?;
    let flags = r.read_u8()?;
    ins.amiga.use_wave = flags & 4 != 0;
    ins.amiga.use_sample = flags & 2 != 0;
    ins.amiga.use_note_map = flags & 1 != 0;
    ins.amiga.wave_length = r.read_u8()?;

    if ins.amiga.use_note_map {
        ensure_full_note_map(&mut ins.amiga.note_map);
        let note_low = if version >= 246 { 0 } else { 60 };
        for note in note_low..180 {
            let mut note_value = r.read_i16()? as i32;
            if version < 246 {
                note_value += 60;
            }
            let sample = r.read_i16()?;
            ins.amiga.note_map[note].note = note_value;
            ins.amiga.note_map[note].sample = sample;
        }
        if version < 152 {
            for note in 0..180 {
                ins.amiga.note_map[note].note = note as i32;
            }
        }
    }
    Ok(())
}

fn parse_feature_snes(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    let next = r.read_u8()?;
    ins.snes.decay = (next >> 4) & 7;
    ins.snes.attack = next & 15;

    let next = r.read_u8()?;
    ins.snes.sustain = (next >> 5) & 7;
    ins.snes.release = next & 31;

    let next = r.read_u8()?;
    ins.snes.use_envelope = next & 0x10 != 0;
    ins.snes.sustain_mode = if next & 0x08 != 0 { 1 } else { 0 };
    ins.snes.gain_mode = next & 7;
    if (1..=3).contains(&ins.snes.gain_mode) {
        ins.snes.gain_mode = 0;
    }

    ins.snes.gain = r.read_u8()?;

    if version >= 131 {
        let next = r.read_u8()?;
        ins.snes.sustain_mode = (next >> 5) & 3;
        ins.snes.decay2 = next & 31;
    }
    Ok(())
}

fn parse_feature_n163(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    ins.namco163.wave = r.read_u32()?;
    ins.namco163.wave_position = r.read_u8()?;
    ins.namco163.wave_length = r.read_u8()?;
    ins.namco163.wave_mode = r.read_u8()?;

    if version >= 164 {
        ins.namco163.per_channel_wave_position = r.read_u8()? != 0;
        if ins.namco163.per_channel_wave_position {
            ins.namco163.channel_wave_positions = r.read_array::<8>()?;
            ins.namco163.channel_wave_lengths = r.read_array::<8>()?;
        }
    }
    Ok(())
}

fn parse_asset_list(
    r: &mut Reader<'_>,
    target: &mut Vec<InstrumentAssetRef>,
    wide: bool,
) -> Result<()> {
    let count = if wide {
        let count = r.read_u16()? as usize;
        if count > 32_768 {
            return Err(Error::invalid(r.abs_pos(), "invalid asset list count"));
        }
        count
    } else {
        r.read_u8()? as usize
    };

    let mut indexes = Vec::with_capacity(count);
    for _ in 0..count {
        indexes.push(if wide {
            r.read_u16()?
        } else {
            r.read_u8()? as u16
        });
    }
    let mut pointers = Vec::with_capacity(count);
    for _ in 0..count {
        pointers.push(r.read_u32()?);
    }
    for (index, pointer) in indexes.into_iter().zip(pointers) {
        target.push(InstrumentAssetRef { index, pointer });
    }
    Ok(())
}

fn parse_feature_mp(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    ins.multipcm = MultiPcmData {
        attack_rate: r.read_u8()?,
        decay1_rate: r.read_u8()?,
        decay_level: r.read_u8()?,
        decay2_rate: r.read_u8()?,
        release_rate: r.read_u8()?,
        rate_correction: r.read_u8()?,
        lfo_rate: r.read_u8()?,
        vibrato_depth: r.read_u8()?,
        am_depth: r.read_u8()?,
        ..Default::default()
    };
    if version >= 221 {
        let next = r.read_u8()?;
        ins.multipcm.damp = next & 1 != 0;
        ins.multipcm.pseudo_reverb = next & 2 != 0;
        ins.multipcm.lfo_reset = next & 4 != 0;
        ins.multipcm.level_direct = next & 8 != 0;
    }
    Ok(())
}

fn parse_feature_su(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    ins.sound_unit.switch_roles = r.read_u8()? != 0;
    if version >= 185 {
        let len = r.read_u8()? as usize;
        ins.sound_unit.hardware_sequence = Vec::with_capacity(len.min(256));
        for _ in 0..len {
            ins.sound_unit
                .hardware_sequence
                .push(SoundUnitSequenceEntry {
                    command: r.read_u8()?,
                    bound: r.read_u8()?,
                    value: r.read_u8()?,
                    speed: r.read_u16()?,
                });
        }
    }
    Ok(())
}

fn parse_feature_ne(ins: &mut Instrument, r: &mut Reader<'_>, version: u16) -> Result<()> {
    let use_map = r.read_u8()? != 0;
    ins.nes_sample_map.use_note_map = use_map;
    ins.nes_sample_map.entries.clear();
    ins.amiga.use_note_map = use_map;
    if use_map {
        ensure_full_note_map(&mut ins.amiga.note_map);
        let note_low = if version >= 246 { 0 } else { 60 };
        for note in note_low..180 {
            let pitch = r.read_u8()?;
            let delta = r.read_u8()?;
            ins.nes_sample_map.entries.push(NeSampleMapEntry {
                note: note as u16,
                pitch,
                delta,
            });
            ins.amiga.note_map[note].dpcm_freq = pitch;
            ins.amiga.note_map[note].dpcm_delta = delta;
        }
    }
    Ok(())
}

fn parse_feature_ef(ins: &mut Instrument, r: &mut Reader<'_>, _version: u16) -> Result<()> {
    let noise = r.read_u8()?;
    ins.esfm.noise = noise & 3;
    for op in &mut ins.esfm.operators {
        let next = r.read_u8()?;
        op.delay = (next >> 5) & 7;
        op.output_level = (next >> 2) & 7;
        op.right = (next >> 1) & 1 != 0;
        op.left = next & 1 != 0;

        let next = r.read_u8()?;
        op.mod_in = next & 7;
        op.fixed = (next >> 3) & 1 != 0;
        op.ct = r.read_u8()?;
        op.dt = r.read_u8()?;
    }
    Ok(())
}

fn parse_feature_s3(ins: &mut Instrument, r: &mut Reader<'_>, _version: u16) -> Result<()> {
    let mut sid3 = Sid3Data::default();
    let flags1 = r.read_u8()?;
    sid3.duty_is_absolute = flags1 & 0x80 != 0;
    sid3.noise_on = flags1 & 0x08 != 0;
    sid3.pulse_on = flags1 & 0x04 != 0;
    sid3.saw_on = flags1 & 0x02 != 0;
    sid3.triangle_on = flags1 & 0x01 != 0;

    sid3.attack = r.read_u8()?;
    sid3.decay = r.read_u8()?;
    sid3.sustain = r.read_u8()?;
    sid3.sustain_rate = r.read_u8()?;
    sid3.release = r.read_u8()?;
    sid3.mix_mode = r.read_u8()?;
    sid3.duty = r.read_u16()?;

    let flags2 = r.read_u8()?;
    sid3.phase_modulation = flags2 & 0x80 != 0;
    sid3.special_wave_on = flags2 & 0x40 != 0;
    sid3.one_bit_noise = flags2 & 0x20 != 0;
    sid3.separate_noise_pitch = flags2 & 0x10 != 0;
    sid3.do_wavetable = flags2 & 0x08 != 0;
    sid3.reset_duty = flags2 & 0x04 != 0;
    sid3.osc_sync = flags2 & 0x02 != 0;
    sid3.ring_mod = flags2 & 0x01 != 0;

    sid3.phase_mod_source = r.read_u8()?;
    sid3.ring_mod_source = r.read_u8()?;
    sid3.sync_source = r.read_u8()?;
    sid3.special_wave = r.read_u8()?;
    sid3.phase_inversion = r.read_u8()?;
    sid3.feedback = r.read_u8()?;

    let filter_count = r.read_u8()?;
    sid3.filter_count = filter_count;
    for filter in sid3.filters.iter_mut().take(filter_count.min(4) as usize) {
        let params1 = r.read_u8()?;
        filter.enabled = params1 & 0x80 != 0;
        filter.init = params1 & 0x40 != 0;
        filter.absolute_cutoff = params1 & 0x20 != 0;
        filter.bind_cutoff_to_note = params1 & 0x10 != 0;
        filter.bind_cutoff_to_note_dir = params1 & 0x08 != 0;
        filter.bind_cutoff_on_note = params1 & 0x04 != 0;
        filter.bind_resonance_to_note = params1 & 0x02 != 0;
        filter.bind_resonance_to_note_dir = params1 & 0x01 != 0;

        let params2 = r.read_u8()?;
        filter.bind_resonance_on_note = params2 & 0x80 != 0;

        filter.cutoff = r.read_i16()?;
        filter.resonance = r.read_u8()?;
        filter.output_volume = r.read_u8()?;
        filter.distortion_level = r.read_u8()?;
        filter.mode = r.read_u8()?;
        filter.filter_matrix = r.read_u8()?;
        filter.bind_cutoff_to_note_strength = r.read_u8()?;
        filter.bind_cutoff_to_note_center = r.read_u8()?;
        filter.bind_resonance_to_note_strength = r.read_u8()?;
        filter.bind_resonance_to_note_center = r.read_u8()?;
    }
    ins.sid3 = Some(sid3);
    Ok(())
}

/// Parses an instrument block (old or new) at the current position in `r`.
/// This is used for .fur instrument pointers. It expects the 4-byte magic to
/// be next.
pub(crate) fn parse_instrument_block(
    data: &[u8],
    pointer: u32,
    song_version: u16,
) -> Result<Instrument> {
    let offset = pointer as usize;
    if offset > data.len() {
        return Err(Error::invalid(offset, "instrument pointer out of bounds"));
    }
    let mut r = Reader::new_at(&data[offset..], offset);
    let magic = r.read_array::<4>()?;
    match &magic {
        b"INST" => {
            let size = r.read_u32()? as usize;
            let payload_len = if size == 0 { r.remaining() } else { size };
            let payload_abs = r.abs_pos();
            let payload = r.read_bytes(payload_len)?;
            parse_legacy_instrument(payload, payload_abs, song_version)
        }
        b"INS2" | b"IN2B" => {
            let size = r.read_u32()? as usize;
            let payload = r.read_bytes(size)?;
            parse_new_instrument_with_version(payload, r.abs_pos() - size, song_version)
        }
        b"FINS" | b"FINB" => {
            let payload = r.read_bytes(r.remaining())?;
            parse_new_instrument_with_version(payload, r.abs_pos() - payload.len(), song_version)
        }
        _ => Err(Error::invalid(
            offset,
            format!("invalid instrument header magic {:?}", magic),
        )),
    }
}
