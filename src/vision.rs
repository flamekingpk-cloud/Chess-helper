use anyhow::{bail, ensure, Result};
use image::imageops::FilterType;
use image::{imageops, DynamicImage, GrayImage};
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct BoardRect {
    pub x: u32,
    pub y: u32,
    pub size: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

struct PieceTemplate {
    fen_char: char,
    gray: GrayImage,
}

pub struct BoardDetector {
    templates: Vec<PieceTemplate>,
    /// เกณฑ์ส่วนเบี่ยงเบนมาตรฐาน (std dev) หรือความแปรปรวนของช่องว่าง
    empty_variance: f64,
    /// เกณฑ์ MSE สูงสุดที่ยอมรับได้สำหรับตัวหมาก
    match_threshold: f64,
}

const CELL: u32 = 48;
/// ตัดขอบรอบช่องออกข้างละ 10 px เพื่อเทียบเฉพาะตัวหมากตรงกลาง (28×28)
/// ช่วยลดผลกระทบจากเส้นขอบกระดาน เงา และตัวอักษรบอกพิกัด (a-h, 1-8)
const MARGIN: u32 = 10;
const CENTER: u32 = CELL - 2 * MARGIN;

impl BoardDetector {
    pub fn load<P: AsRef<Path>>(templates_dir: P) -> Result<Self> {
        let mapping: [(&str, char); 12] = [
            ("wP.png", 'P'),
            ("wN.png", 'N'),
            ("wB.png", 'B'),
            ("wR.png", 'R'),
            ("wQ.png", 'Q'),
            ("wK.png", 'K'),
            ("bP.png", 'p'),
            ("bN.png", 'n'),
            ("bB.png", 'b'),
            ("bR.png", 'r'),
            ("bQ.png", 'q'),
            ("bK.png", 'k'),
        ];

        let mut templates = Vec::with_capacity(12);
        for (filename, ch) in mapping {
            let path = templates_dir.as_ref().join(filename);
            ensure!(path.exists(), "ไม่พบแม่แบบ {}", path.display());
            let img = image::open(&path)?
                .resize_exact(CELL, CELL, FilterType::Triangle)
                .to_luma8();
            templates.push(PieceTemplate {
                fen_char: ch,
                gray: imageops::crop_imm(&img, MARGIN, MARGIN, CENTER, CENTER).to_image(),
            });
        }

        Ok(Self {
            templates,
            empty_variance: 85.0,
            match_threshold: 2800.0,
        })
    }

    /// คำนวณ MSE แบบเร็วโดยอ่านจาก slice ดิบโดยตรง
    fn mse(a: &GrayImage, b: &GrayImage) -> f64 {
        let raw_a = a.as_raw();
        let raw_b = b.as_raw();
        let len = raw_a.len().min(raw_b.len());
        if len == 0 {
            return f64::MAX;
        }
        let sum: f64 = raw_a[..len]
            .iter()
            .zip(&raw_b[..len])
            .map(|(&pa, &pb)| {
                let d = pa as f64 - pb as f64;
                d * d
            })
            .sum();
        sum / len as f64
    }

    /// คำนวณความแปรปรวนของความสว่างภายในช่อง
    fn variance(img: &GrayImage) -> f64 {
        let raw = img.as_raw();
        if raw.is_empty() {
            return 0.0;
        }
        let n = raw.len() as f64;
        let mean = raw.iter().map(|&p| p as f64).sum::<f64>() / n;
        raw.iter()
            .map(|&p| {
                let d = p as f64 - mean;
                d * d
            })
            .sum::<f64>()
            / n
    }

    /// ตรวจจับช่องเดี่ยว: Ok(None) = ช่องว่าง, Err = มีวัตถุแต่จำไม่ได้
    fn detect_square(&self, cell: &GrayImage) -> Result<Option<char>> {
        if Self::variance(cell) < self.empty_variance {
            return Ok(None);
        }

        let best = self
            .templates
            .iter()
            .map(|t| (Self::mse(cell, &t.gray), t.fen_char))
            .min_by(|a, b| a.0.total_cmp(&b.0));

        match best {
            Some((score, ch)) if score <= self.match_threshold => Ok(Some(ch)),
            Some((score, ch)) => bail!(
                "จำตัวหมากไม่ได้ (ใกล้สุดคือ '{}' แต่ค่าต่าง MSE สูงเกิน: {:.1})",
                ch,
                score
            ),
            None => bail!("ไม่มีแม่แบบตัวหมากในระบบ"),
        }
    }

    /// แปลงภาพหน้าจอเป็นรหัสตำแหน่งบนกระดาน (ส่วนแรกของ FEN)
    pub fn screen_to_board_fen(
        &self,
        screen: &DynamicImage,
        board: &BoardRect,
        is_white_bottom: bool,
    ) -> Result<String> {
        ensure!(
            board.size >= 8
                && board
                    .x
                    .checked_add(board.size)
                    .is_some_and(|v| v <= screen.width())
                && board
                    .y
                    .checked_add(board.size)
                    .is_some_and(|v| v <= screen.height()),
            "กรอบกระดานอยู่นอกขอบเขตภาพ"
        );

        let gray = screen
            .crop_imm(board.x, board.y, board.size, board.size)
            .resize_exact(CELL * 8, CELL * 8, FilterType::Triangle)
            .to_luma8();

        let mut ranks: Vec<String> = Vec::with_capacity(8);

        for visual_row in 0..8 {
            let mut empty_count = 0;
            let mut row_str = String::new();

            for visual_col in 0..8 {
                let cell = imageops::crop_imm(
                    &gray,
                    visual_col * CELL + MARGIN,
                    visual_row * CELL + MARGIN,
                    CENTER,
                    CENTER,
                )
                .to_image();

                match self.detect_square(&cell)? {
                    Some(ch) => {
                        if empty_count > 0 {
                            row_str.push(char::from_digit(empty_count, 10).unwrap());
                            empty_count = 0;
                        }
                        row_str.push(ch);
                    }
                    None => empty_count += 1,
                }
            }

            if empty_count > 0 {
                row_str.push(char::from_digit(empty_count, 10).unwrap());
            }
            ranks.push(row_str);
        }

        if !is_white_bottom {
            ranks.reverse();
            for r in &mut ranks {
                *r = r.chars().rev().collect();
            }
        }

        Ok(ranks.join("/"))
    }
}

impl BoardRect {
    pub fn square_center(&self, square: &str, is_white_bottom: bool) -> Option<Point> {
        let bytes = square.as_bytes();
        if bytes.len() < 2 {
            return None;
        }
        let file = (bytes[0] as char).to_ascii_lowercase() as i32 - 'a' as i32;
        let rank = (bytes[1] as char).to_digit(10)? as i32 - 1;

        if !(0..8).contains(&file) || !(0..8).contains(&rank) {
            return None;
        }

        let (col, row) = if is_white_bottom {
            (file, 7 - rank)
        } else {
            (7 - file, rank)
        };

        let cell = self.size as f32 / 8.0;
        Some(Point {
            x: self.x as f32 + (col as f32 + 0.5) * cell,
            y: self.y as f32 + (row as f32 + 0.5) * cell,
        })
    }
}

pub fn move_to_arrow(
    board: &BoardRect,
    uci_move: &str,
    is_white_bottom: bool,
) -> Option<(Point, Point)> {
    if uci_move.len() < 4 {
        return None;
    }
    let start = board.square_center(&uci_move[0..2], is_white_bottom)?;
    let end = board.square_center(&uci_move[2..4], is_white_bottom)?;
    Some((start, end))
}
