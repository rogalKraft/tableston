//! Dictation with the tablet's microphone: recording -> Hex -> typed at the cursor.
use anyhow::{bail, Context, Result};
use std::time::Duration;

/// Runs the `transcribe` action (actions.json) on the recording and returns the text.
/// The recording only exists as a temporary file while Hex reads it.
pub async fn transcribe(wav: &[u8]) -> Result<String> {
    let cmd = crate::actions::command("transcribe").map_err(anyhow::Error::msg)?;
    let (exe, args) = cmd.split_first().context("empty action")?;
    let mut id = [0u8; 8];
    getrandom::getrandom(&mut id).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let file = std::env::temp_dir().join(format!("tableston-{}.wav", crate::hex(&id)));
    std::fs::write(&file, wav)?;
    let out = tokio::time::timeout(
        Duration::from_secs(60),
        tokio::process::Command::new(exe)
            .args(args)
            .arg(&file)
            .creation_flags(crate::NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await;
    let _ = std::fs::remove_file(&file);
    let out = out.context("Hex does not answer")??;
    if !out.status.success() {
        bail!("Hex: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join(" "))
}

/// INPUT with a KEYBDINPUT inside (x64 layout, 40 bytes)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Input {
    kind: u32,
    pad: u32,
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
    pad2: u32,
    extra: usize,
    pad3: u64,
}
const _: () = assert!(std::mem::size_of::<Input>() == 40);

impl Input {
    /// A key by its virtual code; `flags` as in KEYBDINPUT.
    pub fn key(vk: u16, flags: u32) -> Self {
        // SAFETY: only reads the keyboard layout; 0 = code to scan code
        let scan = unsafe { MapVirtualKeyW(vk.into(), 0) } as u16;
        Self::new(vk, scan, flags)
    }

    fn new(vk: u16, scan: u16, flags: u32) -> Self {
        const KEYBOARD: u32 = 1;
        Self { kind: KEYBOARD, pad: 0, vk, scan, flags, time: 0, pad2: 0, extra: 0, pad3: 0 }
    }
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(n: u32, inputs: *const Input, size: i32) -> u32;
    fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
}

/// false: Windows refused, for example because the window has administrator rights.
pub fn send(keys: &[Input]) -> bool {
    // SAFETY: pointer and length describe `keys`; the size is that of INPUT
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), 40) == keys.len() as u32 }
}

/// Types the text into the focused window, leaving the clipboard alone.
pub fn type_text(text: &str) -> Result<()> {
    const UP: u32 = 2;
    const UNICODE: u32 = 4;
    let key = |scan, flags| Input::new(0, scan, flags);
    let keys: Vec<Input> = text.encode_utf16().flat_map(|c| [key(c, UNICODE), key(c, UNICODE | UP)]).collect();
    // small portions: some programs lose characters from one huge burst
    for part in keys.chunks(40) {
        if !send(part) {
            bail!("Windows did not accept the text (window with administrator rights?)");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// `TABLESTON_WAV=file cargo test -- --ignored`: needs Hex and actions.json
    #[tokio::test]
    #[ignore]
    async fn hex_reads_a_recording() {
        let wav = std::fs::read(std::env::var("TABLESTON_WAV").unwrap()).unwrap();
        let text = super::transcribe(&wav).await.unwrap();
        println!("{text}");
        assert!(text.contains("проверка"));
    }
}
