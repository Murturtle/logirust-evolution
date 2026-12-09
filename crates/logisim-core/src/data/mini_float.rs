//! Port of `com.cburch.logisim.util.MiniFloat` plus Java's `Float.floatToFloat16` /
//! `Float.float16ToFloat`, which `Value` uses for 8- and 16-bit floats.

const SIGNIFICAND_WIDTH: i32 = 24;
const EXP_BIAS: i32 = 127;

/// Float.getExponent(f) for finite, non-zero-subnormal-aware inputs (matches Java: subnormals
/// and zero return MIN_EXPONENT - 1 = -127).
fn get_exponent(f: f32) -> i32 {
    (((f.to_bits() >> 23) & 0xff) as i32) - EXP_BIAS
}

pub fn mini_float_143_to_float(mini: i8) -> f32 {
    let arg = i32::from(mini);
    let sign_bit = 0x80 & arg;
    let exp_bits = 0x78 & arg;
    let signif_bits = 0x07 & arg;
    let signif_shift = SIGNIFICAND_WIDTH - 4;
    let sign: f32 = if sign_bit != 0 { -1.0 } else { 1.0 };
    let exp = (exp_bits >> 3) - 7;
    if exp == -7 {
        // 0x1p-9f
        return sign * (f32::from_bits(0x3b00_0000) * signif_bits as f32);
    } else if exp == 8 {
        return if signif_bits == 0 {
            sign * f32::INFINITY
        } else {
            f32::from_bits(((sign_bit << 24) | 0x7f80_0000 | (signif_bits << signif_shift)) as u32)
        };
    }
    let float_exp_bits = (exp + EXP_BIAS) << (SIGNIFICAND_WIDTH - 1);
    f32::from_bits(((sign_bit << 24) | float_exp_bits | (signif_bits << signif_shift)) as u32)
}

pub fn float_to_mini_float_143(f: f32) -> i8 {
    let doppel = f.to_bits() as i32;
    let sign_bit = ((doppel & i32::MIN) >> 24) as i8;
    if f.is_nan() {
        return (i32::from(sign_bit)
            | 0x78
            | ((doppel & 0x0070_0000) >> 20)
            | i32::from((doppel & 0x000f_ffff) != 0)) as i8;
    }
    let abs_f = f.abs();
    // 0x1.0p8f
    if abs_f >= 256.0 {
        return (i32::from(sign_bit) | 0x78) as i8;
    }
    // 0x1.0p-9f * 0.5f
    if abs_f <= f32::from_bits(0x3b00_0000) * 0.5 {
        return sign_bit;
    }
    let mut exp = get_exponent(f);
    let mut expdelta = 0;
    let mut msb = 0;
    if exp < -6 {
        expdelta = -6 - exp;
        exp = -7;
        msb = 0x0080_0000;
    }
    let f_signif_bits = (doppel & 0x007f_ffff) | msb;
    let mut signif_bits = (f_signif_bits >> (20 + expdelta)) as i8;
    let lsb = f_signif_bits & (1 << (20 + expdelta));
    let round = f_signif_bits & (1 << (19 + expdelta));
    let sticky = f_signif_bits & ((1 << (19 + expdelta)) - 1);
    if round != 0 && ((lsb | sticky) != 0) {
        signif_bits = signif_bits.wrapping_add(1);
    }
    (i32::from(sign_bit) | (((exp + 7) << 3) + i32::from(signif_bits))) as i8
}

/// `Float.float16ToFloat((short) bits)`.
pub fn float16_to_float(bits: i16) -> f32 {
    let arg = i32::from(bits);
    let sign_bit = 0x8000 & arg;
    let exp_bits = 0x7c00 & arg;
    let signif_bits = 0x03ff & arg;
    let signif_shift = SIGNIFICAND_WIDTH - 11;
    let sign: f32 = if sign_bit != 0 { -1.0 } else { 1.0 };
    let exp = (exp_bits >> 10) - 15;
    if exp == -15 {
        // 0x1p-24f
        return sign * (f32::from_bits(0x3380_0000) * signif_bits as f32);
    } else if exp == 16 {
        // QUIRK (kept): HotSpot on x86-64 uses the F16C intrinsic (vcvtph2ps), which quiets
        // NaNs (sets the top significand bit). The JDK's software fallback does not. Verified
        // against the reference JVM; non-NaN results are identical either way.
        return if signif_bits == 0 {
            sign * f32::INFINITY
        } else {
            f32::from_bits(((sign_bit << 16) | 0x7fc0_0000 | (signif_bits << signif_shift)) as u32)
        };
    }
    let float_exp_bits = (exp + EXP_BIAS) << (SIGNIFICAND_WIDTH - 1);
    f32::from_bits(((sign_bit << 16) | float_exp_bits | (signif_bits << signif_shift)) as u32)
}

/// `Float.floatToFloat16(f)`.
pub fn float_to_float16(f: f32) -> i16 {
    let doppel = f.to_bits() as i32;
    let sign_bit = ((doppel & i32::MIN) >> 16) as i16;
    if f.is_nan() {
        // QUIRK (kept): matches HotSpot's x86-64 F16C intrinsic (vcvtps2ph): top 10 payload
        // bits are kept, the rest dropped, and the result is forced quiet. The JDK software
        // fallback ORs the low payload bits in instead.
        return (i32::from(sign_bit) | 0x7c00 | 0x0200 | ((doppel & 0x007f_e000) >> 13)) as i16;
    }
    let abs_f = f.abs();
    // 0x1.ffcp15f + 0x0.002p15f = 65520
    if abs_f >= 65520.0 {
        return (i32::from(sign_bit) | 0x7c00) as i16;
    }
    // 0x1.0p-24f * 0.5f
    if abs_f <= f32::from_bits(0x3380_0000) * 0.5 {
        return sign_bit;
    }
    let mut exp = get_exponent(f);
    let mut expdelta = 0;
    let mut msb = 0;
    if exp < -14 {
        expdelta = -14 - exp;
        exp = -15;
        msb = 0x0080_0000;
    }
    let f_signif_bits = (doppel & 0x007f_ffff) | msb;
    let mut signif_bits = (f_signif_bits >> (13 + expdelta)) as i16;
    let lsb = f_signif_bits & (1 << (13 + expdelta));
    let round = f_signif_bits & (1 << (12 + expdelta));
    let sticky = f_signif_bits & ((1 << (12 + expdelta)) - 1);
    if round != 0 && ((lsb | sticky) != 0) {
        signif_bits = signif_bits.wrapping_add(1);
    }
    (i32::from(sign_bit) | (((exp + 15) << 10) + i32::from(signif_bits))) as i16
}
