use std::collections::BTreeMap;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use uncurses::ansi::glyph::{GlyphPayload, GlyphRegistration, GlyphReplies, write_glyph_clear};
use uncurses::event::{Event, GlyphReply};
use uncurses::program::{Probe, Program};
use uncurses::style::Style;
use uncurses::terminal::{Stdin, Stdout};
use uncurses::text::TextSurface;
use uncurses_glyph::GlyphMap;
use uncurses_glyph::vg::{Glyph, Layer, Paint, Solid, Spread, Stop};

type Terminal = Program<Stdin, Stdout>;

struct Icon<'a> {
    name: &'static str,
    fallback: &'static str,
    payload: GlyphPayload<'a>,
    options: &'static [(&'static str, &'static str)],
}

// Original unhinted check outline: one clockwise contour, six on-curve points.
// The signed 16-bit deltas encode (100,500), (200,700), (400,500),
// (800,900), (900,800), (400,200) in a 1000-unit em.
const CHECK_GLYF: &[u8] = &[
    0x00, 0x01, 0x00, 0x64, 0x00, 0xc8, 0x03, 0x84, 0x03, 0x84, 0x00, 0x05, 0x00, 0x00, 0x09, 0x05,
    0x00, 0x64, 0x00, 0x64, 0x00, 0xc8, 0x01, 0x90, 0x00, 0x64, 0xfe, 0x0c, 0x01, 0xf4, 0x00, 0xc8,
    0xff, 0x38, 0x01, 0x90, 0xff, 0x9c, 0xfd, 0xa8,
];

fn main() -> io::Result<()> {
    let vectors = vector_icons()?;
    let mut icons = vec![
        Icon {
            name: "glyf check",
            fallback: "+",
            payload: GlyphPayload::Glyf(CHECK_GLYF),
            options: &[("upm", "1000"), ("aw", "1000"), ("lh", "1000")],
        },
        Icon {
            name: "vg check",
            fallback: "+",
            payload: vectors[0].as_payload(),
            options: &[],
        },
        Icon {
            name: "vg sunset",
            fallback: "*",
            payload: vectors[1].as_payload(),
            options: &[],
        },
    ];
    for (name, fallback, source) in [
        (
            "Noto sunglasses",
            "😎",
            include_str!("../../svg/emoji/noto/sunglasses.vg"),
        ),
        (
            "Noto rocket",
            "🚀",
            include_str!("../../svg/emoji/noto/rocket.vg"),
        ),
        (
            "Noto fire",
            "🔥",
            include_str!("../../svg/emoji/noto/fire.vg"),
        ),
        (
            "Noto party",
            "🎉",
            include_str!("../../svg/emoji/noto/party.vg"),
        ),
        (
            "Twemoji grinning",
            "😀",
            include_str!("../../svg/emoji/twemoji/grinning.vg"),
        ),
        (
            "Twemoji heart",
            "❤️",
            include_str!("../../svg/emoji/twemoji/heart.vg"),
        ),
        (
            "Twemoji pizza",
            "🍕",
            include_str!("../../svg/emoji/twemoji/pizza.vg"),
        ),
        (
            "Twemoji cat",
            "🐱",
            include_str!("../../svg/emoji/twemoji/cat.vg"),
        ),
    ] {
        icons.push(emoji_icon(name, fallback, source)?);
    }
    let mut program = Program::stdio()?;
    let mut glyphs = GlyphMap::new();
    let result = run(&mut program, &mut glyphs, &icons);
    // Clear only the codepoints this application sent, even after an error.
    let clear = glyphs
        .iter()
        .try_for_each(|glyph| {
            write_glyph_clear(
                program.screen_mut(),
                Some(glyph.codepoint),
                GlyphReplies::Silent,
            )
        })
        .and_then(|()| program.screen_mut().flush());
    let finish = program.finish();
    result.and(clear).and(finish)
}

fn emoji_icon(
    name: &'static str,
    fallback: &'static str,
    source: &'static str,
) -> io::Result<Icon<'static>> {
    let (view_box, layers) = source
        .split_once('\n')
        .ok_or_else(|| io::Error::other(format!("{name}: missing vg payload")))?;
    let view_box: Vec<f32> = view_box
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(io::Error::other)?;
    let view_box = view_box
        .try_into()
        .map_err(|_| io::Error::other(format!("{name}: expected four viewBox numbers")))?;
    Ok(Icon {
        name,
        fallback,
        payload: GlyphPayload::Vg {
            view_box,
            layers: layers.trim_end(),
        },
        options: &[("width", "2")],
    })
}

fn vector_icons() -> io::Result<[Glyph; 2]> {
    let stops = [
        Stop {
            offset: 0.0,
            color: Solid::Rgba([255, 195, 113, 255]),
        },
        Stop {
            offset: 1.0,
            color: Solid::Rgba([255, 95, 109, 255]),
        },
    ];
    let check = Glyph::new(
        [0.0, 0.0, 24.0, 24.0],
        &[Layer::stroke(
            "M5 12.5L10 17.5L19 6.5",
            2.5,
            Paint::Solid(Solid::Foreground(1.0)),
        )],
    )
    .map_err(io::Error::other)?;
    let sunset = Glyph::new(
        [0.0, 0.0, 24.0, 24.0],
        &[Layer::fill(
            "M12 2A10 10 0 1 1 11.99 2Z",
            Paint::Linear {
                points: [0.0, 2.0, 0.0, 22.0],
                spread: Spread::Pad,
                transform: None,
                stops: &stops,
            },
        )],
    )
    .map_err(io::Error::other)?;
    Ok([check, sunset])
}

fn run<'a>(
    program: &mut Terminal,
    glyphs: &mut GlyphMap<'a>,
    icons: &[Icon<'a>],
) -> io::Result<()> {
    program.init()?;
    program.enter_alt_screen()?;
    let probe = Probe {
        glyph_protocol: true,
        ..Probe::default()
    };
    let mut caps = probe.query_capabilities(program, &[])?;
    read_until(program, |event| caps.record(event))?;
    program.apply_capabilities(&probe, &caps)?;

    let formats = caps
        .glyph_protocol()
        .map(|support| support.formats.as_slice())
        .unwrap_or_default();
    let support = if formats.is_empty() {
        "Glyph Protocol not advertised.".to_owned()
    } else {
        format!("Advertised formats: {}", formats.join(", "))
    };
    let mut rows = Vec::new();
    let mut pending = BTreeMap::new();
    for (row, icon) in icons.iter().enumerate() {
        let Icon { name, fallback, .. } = icon;
        let format = icon.payload.format();
        if !formats.iter().any(|supported| supported == format) {
            rows.push(format!("{fallback} {name} ({format} not advertised)"));
            continue;
        }
        let codepoint = glyphs.insert(icon.payload).map_err(io::Error::other)?;
        if !icon.options.is_empty() {
            let registration = GlyphRegistration {
                options: icon.options,
                ..*glyphs.get(codepoint).expect("just inserted")
            };
            glyphs.insert_at(registration).map_err(io::Error::other)?;
        }
        pending.insert(codepoint, row);
        rows.push(format!("{fallback} {name} (no registration reply)"));
    }

    if !glyphs.is_empty() {
        glyphs.register_all(program.screen_mut())?;
        program.screen_mut().flush()?;
        read_until(program, |event| {
            if let Event::Glyph(GlyphReply::Register {
                codepoint,
                status,
                reason,
            }) = event
                && let Some(row) = pending.remove(codepoint)
            {
                let Icon { name, fallback, .. } = icons[row];
                rows[row] = if *status == 0 {
                    format!("{codepoint}  {name} (U+{:X})", u32::from(*codepoint))
                } else {
                    format!(
                        "{fallback} {name} (status {status}: {})",
                        reason.as_deref().unwrap_or("registration rejected")
                    )
                };
            }
            pending.is_empty()
        })?;
    }

    loop {
        let screen = program.screen_mut();
        screen.set_str((0, 0), "uncurses: Glyph Protocol", Style::new());
        screen.set_str((0, 2), &support, Style::new());
        for (row, text) in rows.iter().enumerate() {
            screen.set_str((0, row as u16 + 4), text, Style::new());
        }
        screen.set_str(
            (0, rows.len() as u16 + 5),
            "Press any key to quit.",
            Style::new(),
        );
        screen.render()?;
        match program.read_event()? {
            Event::KeyPress(_) => return Ok(()),
            Event::Resize(size) => program.screen_mut().resize((size.col, size.row)),
            _ => {}
        }
    }
}

fn read_until(program: &mut Terminal, mut done: impl FnMut(&Event) -> bool) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if !program.poll_event(Some(remaining))? {
            break;
        }
        while let Some(event) = program.try_read_event()? {
            if let Event::Resize(size) = &event {
                program.screen_mut().resize((size.col, size.row));
            }
            if done(&event) {
                return Ok(());
            }
        }
    }
    Ok(())
}
