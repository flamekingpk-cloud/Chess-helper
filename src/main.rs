mod engine;
mod vision;

use anyhow::{ensure, Result};
use engine::StockfishEngine;
use vision::{move_to_arrow, BoardDetector, BoardRect};

const USAGE: &str =
    "ใช้: chess-helper <ภาพ> <x> <y> <ขนาด> <ตาเดิน w|b> <ฝั่งล่าง w|b> [castling] [en-passant] [depth]";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ensure!((6..=9).contains(&args.len()), USAGE);

    let screen = image::open(&args[0])?;
    let board = BoardRect {
        x: args[1].parse()?,
        y: args[2].parse()?,
        size: args[3].parse()?,
    };
    let turn = args[4].as_str();
    ensure!(
        matches!(turn, "w" | "b") && matches!(args[5].as_str(), "w" | "b"),
        USAGE
    );
    let is_white_bottom = args[5] == "w";
    let castling = args.get(6).map_or("-", String::as_str);
    let en_passant = args.get(7).map_or("-", String::as_str);
    let depth: u8 = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(14);

    let detector = BoardDetector::load("assets/templates")?;
    let board_part = detector.screen_to_board_fen(&screen, &board, is_white_bottom)?;

    ensure!(
        board_part.matches('K').count() == 1 && board_part.matches('k').count() == 1,
        "ตรวจกระดานผิดพลาด (ต้องมีคิงฝั่งละ 1 ตัว): {}",
        board_part
    );

    let full_fen = format!("{} {} {} {} 0 1", board_part, turn, castling, en_passant);

    let mut engine = StockfishEngine::new("./stockfish")?;
    if let Some(best) = engine.best_move(&full_fen, depth)? {
        if let Some((from, to)) = move_to_arrow(&board, &best, is_white_bottom) {
            // ส่งออกเป็น JSON บรรทัดเดียว เพื่อให้ฝั่ง Kotlin/Android หรือ Overlay อ่านไปวาดลูกศรได้ทันที
            println!(
                "{{\"fen\":\"{}\",\"move\":\"{}\",\"from\":[{:.1},{:.1}],\"to\":[{:.1},{:.1}]}}",
                full_fen, best, from.x, from.y, to.x, to.y
            );
        }
    } else {
        println!("{{\"fen\":\"{}\",\"move\":null}}", full_fen);
    }

    Ok(())
}
