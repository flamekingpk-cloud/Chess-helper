use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use anyhow::{bail, Context, Result};

pub struct StockfishEngine {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl StockfishEngine {
    /// เริ่มต้นโปรเซส Stockfish จากพาธไฟล์ไบนารี
    pub fn new(binary_path: &str) -> Result<Self> {
        let mut child = Command::new(binary_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("ไม่สามารถเปิดไฟล์ Stockfish ได้ ตรวจสอบพาธและสิทธิ์การรัน (chmod +x)")?;

        let stdin = child.stdin.take().context("ไม่พบ stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("ไม่พบ stdout")?);

        let mut engine = Self {
            _child: child,
            stdin,
            stdout,
        };

        engine.send("uci")?;
        engine.wait_for("uciok")?;
        engine.send("isready")?;
        engine.wait_for("readyok")?;

        // จำกัดการใช้ RAM (Hash) และ Thread เพื่อประหยัดแบต/แรมบนมือถือ
        engine.send("setoption name Hash value 32")?;
        engine.send("setoption name Threads value 2")?;

        Ok(engine)
    }

    fn send(&mut self, cmd: &str) -> Result<()> {
        writeln!(self.stdin, "{}", cmd)?;
        self.stdin.flush()?;
        Ok(())
    }

    fn wait_for(&mut self, target: &str) -> Result<String> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.stdout.read_line(&mut line)? == 0 {
                bail!("Stockfish ปิดตัวก่อนตอบ \"{}\"", target);
            }
            if line.contains("CRITICAL ERROR") {
                bail!("Stockfish แจ้งข้อผิดพลาด: {}", line.trim());
            }
            if line.starts_with(target) {
                return Ok(line.trim().to_string());
            }
        }
    }

    /// ส่ง FEN ให้ Stockfish วิเคราะห์และคืนค่าตาเดินที่ดีที่สุด (เช่น "e2e4")
    pub fn best_move(&mut self, fen: &str, depth: u8) -> Result<Option<String>> {
        self.send(&format!("position fen {}", fen))?;
        self.send(&format!("go depth {}", depth))?;

        let result_line = self.wait_for("bestmove")?;
        // ตัวอย่างผลลัพธ์: "bestmove e2e4 ponder e7e5"
        let parts: Vec<&str> = result_line.split_whitespace().collect();
        if parts.len() >= 2 && parts[0] == "bestmove" {
            let best = parts[1].to_string();
            if best == "(none)" {
                return Ok(None);
            }
            return Ok(Some(best));
        }
        Ok(None)
    }
}
