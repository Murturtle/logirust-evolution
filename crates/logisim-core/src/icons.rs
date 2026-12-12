//! Tool and component icons (16x16), ported from the `paintIcon` implementations.
//! Drawn through [`Graphics`] with antialiasing (`AppPreferences.UI_ANTIALIASING`).

use crate::gfx::{Color, Font, GeneralPath, Graphics};

pub const ICON_SIZE: i32 = 16;
/// `AppPreferences.ICON_BORDER`
const BORDER: i32 = 2;
/// Value colours used by icons (light theme).
const TRUE_COLOR: Color = Color::from_rgb(0x00D200);
const UNKNOWN_COLOR: Color = Color::from_rgb(0x2828FF);

fn pins(
    g: &mut dyn Graphics,
    icon_size: i32,
    border: i32,
    negate: i32,
    negate_output: bool,
    single: bool,
) {
    if negate_output {
        g.draw_oval(
            icon_size - negate,
            (icon_size - negate) >> 1,
            negate,
            negate,
        );
    }
    let x = icon_size - if negate_output { 0 } else { negate };
    g.draw_line(x, icon_size >> 1, x + border, icon_size >> 1);
    if single {
        g.draw_line(-border, icon_size >> 1, 0, icon_size >> 1);
    } else {
        g.draw_line(-border, icon_size >> 2, 0, icon_size >> 2);
        g.draw_line(-border, (3 * icon_size) >> 2, 0, (3 * icon_size) >> 2);
    }
}

fn and_icon(g: &mut dyn Graphics, size: i32, border: i32, negate: i32, inverted: bool) {
    let ystart = negate >> 1;
    let yend = size - ystart;
    let rad = (yend - ystart) >> 1;
    let (xstart, xend) = (0, size - negate - rad);
    g.save();
    g.translate(f64::from(border), f64::from(border));
    g.draw_polyline(&[xend, xstart, xstart, xend], &[ystart, ystart, yend, yend]);
    g.draw_arc(xend - rad, (size >> 1) - rad, 2 * rad, 2 * rad, -90, 180);
    pins(g, size, border, negate, inverted, false);
    g.restore();
}

fn or_icon(g: &mut dyn Graphics, size: i32, border: i32, negate: i32, inverted: bool) {
    let ystart = negate >> 1;
    let yend = size - ystart;
    let (xstart, xend) = (0, size - negate);
    let f = f64::from;
    let mut p = GeneralPath::new();
    p.move_to(f(xend), f(size >> 1));
    p.quad_to(f((2 * xend) / 3), f(ystart), f(xstart), f(ystart));
    p.quad_to(f(xend / 3), f(size >> 1), f(xstart), f(yend));
    p.quad_to(f((2 * xend) / 3), f(yend), f(xend), f(size >> 1));
    p.close_path();
    g.save();
    g.translate(f64::from(border), f64::from(border));
    g.draw_path(&p);
    pins(g, size, border, negate, inverted, false);
    g.restore();
}

fn xor_icon(g: &mut dyn Graphics, size: i32, border: i32, negate: i32, inverted: bool) {
    let xoff = negate >> 1;
    let ystart = negate >> 1;
    let yend = size - ystart;
    let (xstart, xend) = (0, size - negate);
    let f = f64::from;
    let mut p = GeneralPath::new();
    p.move_to(f(xend), f(size >> 1));
    p.quad_to(f((2 * xend) / 3), f(ystart), f(xstart + xoff), f(ystart));
    p.quad_to(f(xoff + xend / 3), f(size >> 1), f(xstart + xoff), f(yend));
    p.quad_to(f((2 * xend) / 3), f(yend), f(xend), f(size >> 1));
    p.close_path();
    p.move_to(f(xstart), f(ystart));
    p.quad_to(f(xend / 3), f(size >> 1), f(xstart), f(yend));
    p.move_to(f(xstart), f(ystart));
    p.close_path();
    g.save();
    g.translate(f64::from(border), f64::from(border));
    g.draw_path(&p);
    pins(g, size, border, negate, inverted, false);
    g.restore();
}

/// `AbstractGate.paintIconBufferAnsi(g, negate=true, controlled=false)` (the NOT gate).
fn not_icon(g: &mut dyn Graphics) {
    let border = BORDER;
    let size = ICON_SIZE - (border << 1);
    let negate = 4;
    g.save();
    g.translate(f64::from(border), f64::from(border));
    let ystart = negate >> 1;
    let yend = size - ystart;
    let xend = size - negate;
    g.draw_polygon(&[0, xend, 0, 0], &[ystart, size >> 1, yend, ystart]);
    pins(g, size, border, negate, true, true);
    g.restore();
}

fn gate_icon(g: &mut dyn Graphics, name: &str) {
    let border = BORDER;
    let size = ICON_SIZE - (border << 1);
    let negate = 4;
    g.set_stroke_width(1.0);
    match name {
        "AND Gate" => and_icon(g, size, border, negate, false),
        "NAND Gate" => and_icon(g, size, border, negate, true),
        "OR Gate" => or_icon(g, size, border, negate, false),
        "NOR Gate" => or_icon(g, size, border, negate, true),
        "XOR Gate" => xor_icon(g, size, border, negate, false),
        "XNOR Gate" => xor_icon(g, size, border, negate, true),
        "NOT Gate" => not_icon(g),
        _ => {}
    }
}

fn pin_icon(g: &mut dyn Graphics, output: bool) {
    // Classic (default) appearance, east-facing.
    g.set_stroke_width(1.0);
    let icon_offset = 4;
    let box_w = ICON_SIZE - (icon_offset << 1);
    let pin_w = 3;
    let pinx = icon_offset + box_w;
    let piny = icon_offset + (box_w >> 1) - (pin_w >> 1);
    if output {
        g.draw_oval(icon_offset, icon_offset, box_w, box_w);
    } else {
        g.draw_rect(icon_offset, icon_offset, box_w, box_w);
    }
    g.set_color(TRUE_COLOR);
    g.fill_oval(
        icon_offset + (box_w >> 2),
        icon_offset + (box_w >> 3),
        box_w >> 1,
        (3 * box_w) >> 2,
    );
    g.fill_oval(pinx, piny, pin_w, pin_w);
}

/// `AbstractGate.paintIconBufferAnsi` (Buffer, Controlled Buffer/Inverter).
fn buffer_icon(g: &mut dyn Graphics, negate_out: bool, controlled: bool) {
    let border = BORDER;
    let size = ICON_SIZE - (border << 1);
    let negate = 4;
    g.set_stroke_width(1.0);
    g.save();
    g.translate(f64::from(border), f64::from(border));
    let ystart = negate >> 1;
    let yend = size - ystart;
    let xend = size - negate;
    g.draw_polygon(&[0, xend, 0, 0], &[ystart, size >> 1, yend, ystart]);
    pins(g, size, border, negate, negate_out, true);
    if controlled {
        g.draw_line(
            xend >> 1,
            ((3 * (yend - ystart)) >> 2) + ystart,
            xend >> 1,
            yend,
        );
    }
    g.restore();
}

/// `AbstractGate.paintIconIEC` for the parity gates ("2k" / "2k+1").
fn parity_icon(g: &mut dyn Graphics, label: &str) {
    let border = BORDER;
    let size = ICON_SIZE - (border << 1);
    let negate = 4;
    g.set_stroke_width(1.0);
    g.save();
    g.translate(f64::from(border), f64::from(border));
    g.draw_rect(0, 0, size - negate, size);
    g.set_font(Font {
        family: "SansSerif",
        bold: true,
        size: size / 2,
    });
    let cx = (size - negate) / 2;
    if label.len() < 3 {
        g.draw_text(
            label,
            cx,
            size / 2,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
    } else {
        g.draw_text(
            &label[..2],
            cx,
            size / 4,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
        g.draw_text(
            &label[2..],
            cx,
            (3 * size) / 4,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
    }
    pins(g, size, border, negate, false, false);
    g.restore();
}

/// `CounterIcon.paintIcon` (count = 42).
fn counter_icon(g: &mut dyn Graphics) {
    g.set_stroke_width(1.0);
    g.draw_rect(1, 0, 6, 16);
    g.draw_rect(9, 0, 6, 16);
    g.set_font(Font {
        family: "SansSerif",
        bold: false,
        size: 6,
    });
    for i in -1..=1i32 {
        let y = ((8.5 + f64::from(i) * 5.0) as i32).max(0);
        g.draw_text(
            &((42 + i) % 10).to_string(),
            12,
            y,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
        g.draw_text(
            &(4 + i).to_string(),
            4,
            y,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
    }
}

/// `TtyIcon.paintIcon`
fn tty_icon(g: &mut dyn Graphics) {
    g.set_color(Color::BLUE);
    g.fill_round_rect(0, 3, 16, 10, 3, 3);
    g.set_color(Color::BLACK);
    g.set_stroke_width(1.0);
    g.draw_round_rect(0, 3, 16, 10, 3, 3);
    g.set_font(Font {
        family: "monospaced",
        bold: true,
        size: 5,
    });
    g.set_color(Color::from_rgb(0xFFFF00));
    g.draw_text(
        "Hel",
        ICON_SIZE / 2,
        ICON_SIZE / 2,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
}

/// `KeyboardIcon.paintIcon` (state 0)
fn keyboard_icon(g: &mut dyn Graphics) {
    let wh = 12;
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0xC0C0C0));
    g.fill_polygon(&[0, wh, 14, 3], &[11, 11, 14, 14]);
    g.set_color(Color::BLACK);
    g.draw_polygon(&[0, wh, 14, 3], &[11, 11, 14, 14]);
    g.set_color(Color::from_rgb(0xC0C0C0));
    g.fill_polygon(&[wh, wh, 14, 14], &[0, wh, 14, 3]);
    g.set_color(Color::BLACK);
    g.draw_polygon(&[wh, wh, 14, 14], &[0, wh, 14, 3]);
    g.set_color(Color::WHITE);
    g.fill_rect(0, 0, wh, wh);
    g.set_color(Color::BLACK);
    g.draw_rect(0, 0, wh, wh);
    g.set_font(Font {
        family: "Dialog",
        bold: false,
        size: wh,
    });
    g.set_color(Color::BLUE);
    g.draw_text(
        "K",
        wh / 2,
        wh / 2,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
}

/// `RandomIcon.paintIcon`
fn random_icon(g: &mut dyn Graphics) {
    g.draw_round_rect(0, 0, 16, 16, 5, 5);
    g.fill_oval(2, 2, 3, 3);
    g.fill_oval(6, 6, 3, 3);
    g.fill_oval(2, 10, 3, 3);
    g.fill_oval(10, 2, 3, 3);
    g.fill_oval(10, 10, 3, 3);
}

/// `ShifterIcon.paintIcon` (state 2: "010")
fn shift_reg_icon(g: &mut dyn Graphics) {
    g.set_stroke_width(1.0);
    g.draw_rect(0, 4, 16, 8);
    g.set_font(Font {
        family: "Dialog",
        bold: true,
        size: 6,
    });
    g.draw_text(
        "010",
        8,
        8,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
}

/// `LedMatrixIcon.paintIcon`
/// `LedBarIcon`
fn led_bar_icon(g: &mut dyn Graphics) {
    g.set_color(Color::from_rgb(0x404040));
    g.fill_rect(0, 0, ICON_SIZE, ICON_SIZE);
    g.set_color(Color::from_rgb(0x00FF00));
    g.fill_rect(2, 2, 5, 12);
    g.set_color(Color::from_rgb(0x808080));
    g.fill_rect(9, 2, 5, 12);
}

fn dot_matrix_icon(g: &mut dyn Graphics) {
    g.set_stroke_width(2.0);
    g.set_color(Color::WHITE);
    g.fill_rect(0, 0, 16, 16);
    g.set_color(Color::BLACK);
    g.draw_rect(0, 0, 16, 16);
    for i in 0..4 {
        for j in 0..4 {
            // Color.RED.darker() / Color.GREEN.darker()
            g.set_color(if i == 2 && j == 1 {
                Color::from_rgb(0xB20000)
            } else {
                Color::from_rgb(0x00B200)
            });
            g.fill_oval(2 + i * 3, 2 + j * 3, 3, 3);
        }
    }
}

/// `JoystickIcon.paintIcon` (state 1)
fn joystick_icon(g: &mut dyn Graphics) {
    g.set_color(Color::from_rgb(0x00002F)); // Color.BLUE.darker().darker()
    g.fill_polygon(&[0, 6, 4, 2], &[13, 13, 15, 15]);
    g.fill_polygon(&[10, 16, 14, 12], &[13, 13, 15, 15]);
    g.set_stroke_width(2.0);
    g.set_color(Color::BLACK);
    g.draw_line(13, 3, 9, 11);
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0xFF0000));
    g.fill_oval(11, 1, 4, 4);
    g.draw_oval(11, 1, 4, 4);
    g.set_color(Color::BLUE);
    g.fill_round_rect(0, 10, 16, 4, 2, 2);
    g.draw_round_rect(0, 10, 16, 4, 2, 2);
}

/// `BuzzerIcon.paintIcon`
fn buzzer_icon(g: &mut dyn Graphics) {
    g.set_stroke_width(1.0);
    g.draw_oval(1, 1, 14, 14);
    g.draw_oval(3, 3, 10, 10);
    g.draw_oval(4, 4, 8, 8);
    g.draw_oval(6, 6, 5, 5);
    g.draw_line(1, 8, 15, 8);
    g.draw_line(8, 1, 8, 15);
    g.fill_oval(7, 7, 3, 3);
}

fn poke_icon(g: &mut dyn Graphics) {
    let s = |v: f64| v;
    let mut p = GeneralPath::new();
    p.move_to(s(6.0), s(15.0));
    p.quad_to(s(5.0), s(10.0), s(1.0), s(7.0));
    p.quad_to(s(2.5), s(4.0), s(4.0), s(7.0));
    p.quad_to(s(6.0), s(6.0), s(6.0), s(10.0));
    p.line_to(s(6.0), s(1.0));
    p.quad_to(s(7.0), s(-1.0), s(8.0), s(1.0));
    p.line_to(s(8.0), s(8.0));
    p.quad_to(s(9.0), s(2.0), s(10.0), s(8.0));
    p.quad_to(s(11.0), s(2.0), s(12.0), s(8.0));
    p.line_to(s(12.0), s(9.0));
    p.quad_to(s(13.0), s(4.0), s(14.0), s(9.0));
    p.quad_to(s(12.0), s(11.0), s(13.0), s(15.0));
    g.set_stroke_width(1.0);
    g.set_color(Color::from_rgb(0xF0B8A0));
    g.fill_path(&p);
    g.set_color(Color::BLACK);
    g.draw_path(&p);
}

fn select_icon(g: &mut dyn Graphics) {
    g.fill_polygon(&[3, 3, 7, 10, 11, 9, 14], &[0, 17, 12, 16, 16, 12, 12]);
}

fn wiring_icon(g: &mut dyn Graphics) {
    let pts = [3, 13, 8, 13, 8, 3, 13, 3];
    g.set_stroke_width(2.0);
    let mut i = 0;
    while i < pts.len() - 2 {
        g.draw_line(pts[i], pts[i + 1], pts[i + 2], pts[i + 3]);
        i += 2;
    }
    g.set_color(TRUE_COLOR);
    g.fill_oval(1, 11, 5, 5);
    g.set_color(UNKNOWN_COLOR);
    g.fill_oval(11, 1, 5, 5);
}

fn text_icon(g: &mut dyn Graphics) {
    g.set_font(Font {
        family: "SansSerif",
        bold: true,
        size: ICON_SIZE,
    });
    g.draw_text(
        "A",
        ICON_SIZE / 2,
        ICON_SIZE / 2,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
}

/// `ArithmeticIcon(op, charsPerLine)`: boxed bold text (`paintIcon`).
fn arithmetic_icon(g: &mut dyn Graphics, op: &str, chars_per_line: usize) {
    let w = ICON_SIZE;
    g.set_stroke_width(2.0);
    let n = op.chars().count();
    let scale = if n >= chars_per_line {
        chars_per_line as i32
    } else {
        1
    };
    let y_off = if n > chars_per_line { w >> 2 } else { w >> 1 };
    g.set_font(Font {
        family: "SansSerif",
        bold: true,
        size: w / scale,
    });
    g.draw_rect(1, 1, w - 2, w - 2);
    let first: String = op.chars().take(chars_per_line).collect();
    g.draw_text(
        &first,
        w / 2,
        y_off,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
    if n > chars_per_line {
        let second: String = op
            .chars()
            .skip(chars_per_line)
            .take(chars_per_line)
            .collect();
        g.draw_text(
            &second,
            w / 2,
            3 * y_off,
            crate::gfx::H_CENTER,
            crate::gfx::V_CENTER_OVERALL,
        );
    }
}

/// `PlexerIcon(demux, singleInput)`
fn plexer_icon(g: &mut dyn Graphics, demux: bool, single: bool) {
    const XPOS: [i32; 4] = [4, 4, 10, 10];
    const YPOS: [i32; 4] = [0, 14, 9, 5];
    g.set_stroke_width(2.0);
    let mut xs = [0; 4];
    let mut ys = [0; 4];
    let off = if demux { 2 } else { 0 };
    for i in 0..4 {
        xs[i] = XPOS[(i + off) & 3];
        ys[i] = YPOS[i];
    }
    g.draw_polygon(&xs, &ys);
    let x = if demux { 7 } else { 8 };
    g.draw_line(x, 11, x, 15);
    let ox = if demux { XPOS[0] - 1 } else { XPOS[2] - 1 };
    let oy = YPOS[3] + 1;
    g.set_color(TRUE_COLOR);
    g.fill_oval(ox, oy, 3, 3);
    let ix = if demux { XPOS[2] - 1 } else { XPOS[0] - 1 };
    if single {
        g.fill_oval(ix, oy, 3, 3);
    } else {
        g.fill_oval(ix, 1, 3, 3);
        g.fill_oval(ix, 11, 3, 3);
    }
}

/// `FlipFlopIcon` (evolution appearance, the default).
fn flipflop_icon(g: &mut dyn Graphics, kind: &str) {
    if kind == "R" {
        for i in (0..3).rev() {
            g.set_color(Color::WHITE);
            g.fill_rect((i + 1) * 2, 4 - i * 2, 8, 12);
            g.set_color(Color::BLACK);
            g.draw_rect((i + 1) * 2, 4 - i * 2, 8, 12);
        }
        g.draw_polygon(&[2, 5, 2], &[11, 12, 13]);
        g.draw_line(0, 12, 2, 12);
        g.fill_rect(0, 5, 2, 2);
        g.fill_rect(10, 5, 6, 2);
        return;
    }
    g.draw_rect(4, 0, 8, 16);
    g.draw_line(0, 3, 4, 3);
    g.draw_line(12, 3, 15, 3);
    if kind == "JK" || kind == "SR" {
        g.draw_line(0, 7, 4, 7);
    }
    g.draw_line(0, 12, 4, 12);
    g.draw_polygon(&[4, 7, 4], &[11, 12, 13]);
    g.draw_oval(12, 10, 4, 4);
    let mut p = GeneralPath::new();
    match kind {
        "D" => {
            p.move_to(7.0, 5.0);
            p.line_to(6.0, 5.0);
            p.line_to(6.0, 2.0);
            p.line_to(7.0, 2.0);
            p.quad_to(10.0, 4.0, 7.0, 5.0);
        }
        "T" => {
            p.move_to(6.0, 2.0);
            p.line_to(8.0, 2.0);
            p.move_to(7.0, 2.0);
            p.line_to(7.0, 4.0);
        }
        "JK" => {
            p.move_to(6.0, 2.0);
            p.line_to(8.0, 2.0);
            p.line_to(8.0, 4.0);
            p.quad_to(7.0, 6.0, 6.0, 4.0);
            p.move_to(6.0, 6.0);
            p.line_to(6.0, 8.0);
            p.move_to(8.0, 6.0);
            p.line_to(7.0, 7.0);
            p.line_to(8.0, 8.0);
        }
        _ => {
            p.move_to(7.0, 1.0);
            p.curve_to(4.0, 2.0, 9.0, 4.0, 6.0, 5.0);
            p.move_to(6.0, 9.0);
            p.line_to(6.0, 6.0);
            p.quad_to(9.0, 7.0, 7.0, 8.0);
            p.line_to(8.0, 9.0);
        }
    }
    g.draw_path(&p);
}

/// `PullResistorIcon` (shaped appearance, the default)
fn pull_icon(g: &mut dyn Graphics) {
    let xp = [8, 6, 10, 6, 10, 6, 8];
    let yp = [4, 5, 7, 9, 11, 13, 14];
    g.draw_polyline(&xp, &yp);
    g.draw_line(xp[0], yp[6], xp[0], 16);
    g.set_color(Color::from_rgb(0x006400)); // Value.FALSE.getColor()
    g.draw_line(xp[1], 0, xp[2], 0);
    g.draw_line(xp[0], 0, xp[0], yp[0]);
}

/// `ProjectAddIcon` (add / remove circuit; the remove variant is the red cross rotated 45 degrees)
fn project_add_icon(g: &mut dyn Graphics, remove: bool) {
    let pts: [i32; 24] = [
        2, 6, 6, 6, 6, 2, 9, 2, 9, 6, 13, 6, 13, 9, 9, 9, 9, 13, 6, 13, 6, 9, 2, 9,
    ];
    let xs: Vec<i32> = pts.iter().step_by(2).copied().collect();
    let ys: Vec<i32> = pts.iter().skip(1).step_by(2).copied().collect();
    if remove {
        g.set_color(Color::from_rgb(0xFF0000));
        g.translate(8.0, 8.0);
        g.rotate(std::f64::consts::PI / 4.0);
        g.translate(-8.0, -8.0);
    } else {
        g.set_color(Color::from_rgb(0x00B200)); // Color.GREEN.darker()
    }
    g.fill_polygon(&xs, &ys);
    g.set_color(Color::from_rgb(if remove { 0xB20000 } else { 0x007C00 }));
    g.draw_polygon(&xs, &ys);
}

/// `FatArrowIcon` (NORTH / SOUTH)
fn fat_arrow_icon(g: &mut dyn Graphics, south: bool) {
    let xs = [2, 7, 12, 9, 9, 5, 5];
    let ys = [7, 2, 7, 7, 12, 12, 7];
    g.translate(7.0, 7.0);
    if south {
        g.rotate(std::f64::consts::PI);
    }
    g.translate(-7.0, -7.0);
    g.set_color(Color::BLUE);
    g.fill_polygon(&xs, &ys);
    g.set_color(Color::from_rgb(0x0000B2)); // Color.blue.darker()
    g.draw_polygon(&xs, &ys);
}

/// `AppearEditIcon`: the classic subcircuit icon with a pencil
fn appear_edit_icon(g: &mut dyn Graphics) {
    // SubcircuitFactory.paintClasicIcon
    let outline = Color::BLACK;
    g.set_stroke_width(2.0);
    g.set_color(Color::from_rgb(0x808080));
    g.draw_arc(6, -2, 4, 6, 180, 180);
    g.set_color(outline);
    g.draw_rect(2, 1, 12, 14);
    for y in 0..3 {
        g.set_color(Color::from_rgb(if y == 1 { 0x00D200 } else { 0x006400 }));
        g.fill_oval(1, y * 4 + 3, 3, 3);
        if y < 2 {
            g.set_color(Color::from_rgb(0x2828FF));
            g.fill_oval(12, y * 4 + 3, 3, 3);
        }
    }
    let poly = |g: &mut dyn Graphics, c: u32, p: &[i32]| {
        g.set_color(Color::from_rgb(c));
        let xs: Vec<i32> = p.iter().step_by(2).copied().collect();
        let ys: Vec<i32> = p.iter().skip(1).step_by(2).copied().collect();
        g.fill_polygon(&xs, &ys);
    };
    poly(g, 0xFF00FF, &[0, 14, 1, 15, 0, 15]);
    poly(g, 0x8B4513, &[0, 13, 13, 0, 15, 2, 2, 15]);
    poly(g, 0xD2B48C, &[0, 13, 1, 12, 3, 15, 2, 15]);
    poly(g, 0x808080, &[12, 1, 13, 0, 15, 2, 14, 3]);
}

/// `ImageIcon`
fn image_icon(g: &mut dyn Graphics) {
    g.draw_rect(1, 1, 13, 13);
    g.set_color(Color::from_rgb(0xFACC15));
    g.fill_oval(3, 3, 4, 4);
    g.set_color(Color::from_rgb(0x22C55E));
    g.fill_polygon(&[2, 7, 10, 13, 13, 2], &[13, 7, 10, 7, 13, 13]);
}

/// `TransistorIcon`
fn transistor_icon(g: &mut dyn Graphics, n_type: bool) {
    let xp = [0, 3, 3, 13, 13, 16];
    let yp = [12, 12, 8, 8, 12, 12];
    g.draw_polyline(&xp, &yp);
    let (m, s) = (8, 2);
    g.draw_line(xp[1], yp[2] - s, xp[xp.len() - 2], yp[2] - s);
    let mut gate_in = 3;
    if !n_type {
        g.draw_oval(m - s, s, s * 2, s * 2);
        gate_in -= 2;
    }
    g.draw_line(m, 0, m, gate_in * s);
}

/// `TransmissionGateIcon`
fn transmission_gate_icon(g: &mut dyn Graphics) {
    let (x0, x1, y0, y1) = (4, 12, 6, 10);
    let (e, m, s) = (16, 8, 2);
    g.draw_rect(x0, y0, x1 - x0, y1 - y0);
    g.draw_line(x0, y0 - s, x1, y0 - s);
    g.draw_line(x0, y1 + s, x1, y1 + s);
    g.draw_line(m, y1 + s, m, e);
    g.draw_oval(m - s, 0, s * 2, s * 2);
    g.draw_line(0, m, x0, m);
    g.draw_line(e, m, x1, m);
}

/// `LedIcon(false)`
fn led_icon(g: &mut dyn Graphics) {
    let cur = g.color();
    g.set_color(Color::from_rgb(0xFF0000));
    g.fill_oval(2, 2, 12, 12);
    g.set_color(cur);
    g.set_stroke_width(2.0);
    g.draw_oval(2, 2, 12, 12);
}

/// `SevenSegmentIcon`; digit 7 for the 7-segment display, 10 ("A") for the hex digit.
fn seven_seg_icon(g: &mut dyn Graphics, hex: bool) {
    let icon = g.color();
    let inactive = Color::from_rgb(0x999999);
    // (segment letter index, line) in drawing order A, B, C, D, F, E, G
    let on_a = true;
    let (on_b, on_c, on_d, on_e, on_f, on_g) = if hex {
        (true, true, false, true, true, true)
    } else {
        (true, true, false, false, false, false)
    };
    g.set_stroke_width(2.0);
    g.set_color(icon);
    g.draw_rect(2, 0, 10, 16);
    let c = |on: bool| {
        if on {
            Color::from_rgb(0xFF0000)
        } else {
            inactive
        }
    };
    g.set_color(c(on_a));
    g.draw_line(5, 3, 8, 3);
    g.set_color(c(on_b));
    g.draw_line(9, 4, 9, 7);
    g.set_color(c(on_c));
    g.draw_line(9, 9, 9, 12);
    g.set_color(c(on_d));
    g.draw_line(5, 13, 8, 13);
    g.set_color(c(on_f));
    g.draw_line(4, 4, 4, 7);
    g.set_color(c(on_e));
    g.draw_line(4, 9, 4, 12);
    g.set_color(c(on_g));
    g.draw_line(5, 8, 8, 8);
}

/// `ButtonIcon`
fn button_icon(g: &mut dyn Graphics) {
    let wh = 12;
    let light = Color::from_rgb(0xC0C0C0);
    g.set_color(light);
    g.fill_polygon(&[0, wh, 14, 3], &[11, 11, 14, 14]);
    g.set_color(Color::BLACK);
    g.draw_polygon(&[0, wh, 14, 3], &[11, 11, 14, 14]);
    g.set_color(light);
    g.fill_polygon(&[wh, wh, 14, 14], &[0, wh, 14, 3]);
    g.set_color(Color::BLACK);
    g.draw_polygon(&[wh, wh, 14, 14], &[0, wh, 14, 3]);
    g.set_color(Color::WHITE);
    g.fill_rect(0, 0, wh, wh);
    g.set_color(Color::BLACK);
    g.draw_rect(0, 0, wh, wh);
    g.set_font(Font {
        family: "SansSerif",
        bold: false,
        size: wh,
    });
    g.set_color(Color::from_rgb(0x0000FF));
    g.draw_text(
        "B",
        wh / 2,
        wh / 2,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
}

/// `DipSwitchIcon`
fn dip_icon(g: &mut dyn Graphics) {
    g.set_color(Color::from_rgb(0x0000FF));
    g.fill_rect(0, 0, ICON_SIZE, ICON_SIZE);
    let (w, h) = (8, 5);
    g.set_color(Color::WHITE);
    g.set_font(Font {
        family: "SansSerif",
        bold: false,
        size: (f64::from(ICON_SIZE) / 2.5) as i32,
    });
    g.draw_text(
        "1",
        (3 * ICON_SIZE) / 4,
        ICON_SIZE / 4,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
    g.draw_text(
        "2",
        (3 * ICON_SIZE) / 4,
        (3 * ICON_SIZE) / 4,
        crate::gfx::H_CENTER,
        crate::gfx::V_CENTER_OVERALL,
    );
    g.fill_rect(2, 2, w, h);
    g.fill_rect(2, 9, w, h);
    g.set_color(Color::from_rgb(0x808080));
    // QUIRK (kept): `scale(2) + w >> 1` parses as `(2 + w) >> 1`
    g.fill_rect((2 + w) >> 1, 2, w >> 1, h);
    g.fill_rect(2, 9, w >> 1, h);
}

/// Paints the icon for a toolbar/explorer entry. Returns false when there is no icon yet.
/// `tool` is the internal name; `output_pin` selects the output-pin variant of "Pin".
pub fn paint_icon(g: &mut dyn Graphics, tool: &str, output_pin: bool) -> bool {
    g.set_color(Color::BLACK); // COMPONENT_ICON_COLOR
    g.set_stroke_width(1.0);
    match tool {
        "Poke Tool" => poke_icon(g),
        "Edit Tool" => select_icon(g),
        "Wiring Tool" => wiring_icon(g),
        "Text Tool" => text_icon(g),
        "Pin" => pin_icon(g, output_pin),
        "AND Gate" | "NAND Gate" | "OR Gate" | "NOR Gate" | "XOR Gate" | "XNOR Gate"
        | "NOT Gate" => gate_icon(g, tool),
        "Buffer" => buffer_icon(g, false, false),
        "Controlled Buffer" => buffer_icon(g, false, true),
        "Controlled Inverter" => buffer_icon(g, true, true),
        "Even Parity" => parity_icon(g, "2k"),
        "Odd Parity" => parity_icon(g, "2k+1"),
        "Counter" => counter_icon(g),
        "TTY" => tty_icon(g),
        "DotMatrix" => dot_matrix_icon(g),
        "RGB Video" | "Buffered RGB Video" => crate::std::video::paint_icon(g),
        "LedBar" => led_bar_icon(g),
        "Joystick" => joystick_icon(g),
        "Buzzer" => buzzer_icon(g),
        "Shift Register" => shift_reg_icon(g),
        "Random" => random_icon(g),
        "Keyboard" => keyboard_icon(g),
        "Pull Resistor" => pull_icon(g),
        "Image" => image_icon(g),
        "ProjectAdd" => project_add_icon(g, false),
        "ProjectRemove" => project_add_icon(g, true),
        "FatArrowNorth" => fat_arrow_icon(g, false),
        "FatArrowSouth" => fat_arrow_icon(g, true),
        "AppearEdit" => appear_edit_icon(g),
        "Transistor" => transistor_icon(g, false),
        "Transmission Gate" => transmission_gate_icon(g),
        "LED" => led_icon(g),
        "7-Segment Display" => seven_seg_icon(g, false),
        "Hex Digit Display" => seven_seg_icon(g, true),
        "Button" => button_icon(g),
        "DipSwitch" => dip_icon(g),
        "Adder" => arithmetic_icon(g, "+", 2),
        "Subtractor" => arithmetic_icon(g, "-", 2),
        "Divider" => arithmetic_icon(g, "\u{f7}", 2),
        "Negator" => arithmetic_icon(g, "-x", 2),
        "Comparator" => arithmetic_icon(g, "\u{2276}", 2),
        "Shifter" => arithmetic_icon(g, "\u{2b05}", 2),
        "Absolute" => arithmetic_icon(g, "abs", 3),
        "MinMax" => arithmetic_icon(g, "minmax", 3),
        "SquareRoot" => arithmetic_icon(g, "\u{221a}", 2),
        "Exponentiator" => arithmetic_icon(g, "y\u{02e3}", 2),
        "BitAdder" => arithmetic_icon(g, "#", 2),
        "BitFinder" => arithmetic_icon(g, "?", 2),
        "Multiplier" => arithmetic_icon(g, "\u{d7}", 2),
        "RAM" => arithmetic_icon(g, "RAM", 3),
        "ROM" => arithmetic_icon(g, "ROM", 3),
        "Priority Encoder" => arithmetic_icon(g, "Pri", 2),
        "Multiplexer" => plexer_icon(g, false, false),
        "Demultiplexer" => plexer_icon(g, true, false),
        "Decoder" => plexer_icon(g, true, false),
        "BitSelector" => plexer_icon(g, false, true),
        "D Flip-Flop" => flipflop_icon(g, "D"),
        "T Flip-Flop" => flipflop_icon(g, "T"),
        "J-K Flip-Flop" => flipflop_icon(g, "JK"),
        "S-R Flip-Flop" => flipflop_icon(g, "SR"),
        "Register" => flipflop_icon(g, "R"),
        _ => return false,
    }
    true
}
