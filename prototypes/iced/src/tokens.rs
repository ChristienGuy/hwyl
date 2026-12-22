use iced::Color;

fn hex(h: u32) -> Color {
    Color::from_rgb8((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub bg: Color,
    pub surface: Color,
    pub hud_bg: Color,
    pub text: Color,
    pub text_soft: Color,
    pub muted: Color,
    pub line: Color,
    pub violet: Color,
    pub teal: Color,
    pub amber: Color,
    pub green: Color,
    pub red: Color,
}

impl Tokens {
    pub fn new(dark: bool) -> Self {
        if dark {
            Tokens {
                bg: hex(0x17161B),
                surface: hex(0x211F27),
                hud_bg: Color { a: 0.94, ..hex(0x1E1C24) },
                text: hex(0xECEAF0),
                text_soft: hex(0xC9C6D1),
                muted: hex(0x8D8A96),
                line: hex(0x34313D),
                violet: hex(0x9B87FF),
                teal: hex(0x3CCFC0),
                amber: hex(0xF0B429),
                green: hex(0x3FB950),
                red: hex(0xF0555A),
            }
        } else {
            Tokens {
                bg: hex(0xFBFAF8),
                surface: hex(0xF1EFF5),
                hud_bg: Color { a: 0.95, ..hex(0xFFFFFF) },
                text: hex(0x1C1B1F),
                text_soft: hex(0x3A3840),
                muted: hex(0x77737F),
                line: hex(0xDDD9E4),
                violet: hex(0x6D4AFF),
                teal: hex(0x0E9384),
                amber: hex(0xC47F00),
                green: hex(0x2EA44F),
                red: hex(0xE5484D),
            }
        }
    }
}
