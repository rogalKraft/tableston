//! The keyboard on the tablet (android/…/Keyboard.kt): `key <mods> <vk> <character>`.
//! mods: any of c a w s (Ctrl, Alt, Win, Shift) or `-`; character: its code or 0. A character is
//! typed as it is, whatever layout Windows has; with Ctrl, Alt or Win the key itself is pressed.
use anyhow::{bail, Context, Result};

const UP: u32 = 2;
const EXTENDED: u32 = 1;

pub fn press(line: &str) -> Result<()> {
    let (mods, vk, code) = read(line).context("strange key")?;
    if let Some(c) = code {
        return crate::voice::type_text(c.encode_utf8(&mut [0; 4]));
    }
    let mut all: Vec<(u16, u32)> = mods.iter().map(|m| (*m, 0)).collect();
    all.extend([(vk, 0), (vk, UP)]);
    all.extend(mods.iter().rev().map(|m| (*m, UP)));
    let inputs: Vec<_> = all.iter().map(|&(vk, flags)| crate::voice::Input::key(vk, flags | if extended(vk) { EXTENDED } else { 0 })).collect();
    if !crate::voice::send(&inputs) {
        bail!("Windows did not accept the key (window with administrator rights?)");
    }
    Ok(())
}

/// Virtual keys to hold, the key, the character. None: not a key of our keyboard.
fn read(line: &str) -> Option<(Vec<u16>, u16, Option<char>)> {
    let mut it = line.split(' ');
    let (mods, vk, code) = (it.next()?, it.next()?.parse().ok()?, it.next()?.parse::<u32>().ok()?);
    if it.next().is_some() || !matches!(vk, 8 | 9 | 13 | 27 | 32 | 37..=40 | 46 | 48..=57 | 65..=91 | 186..=192 | 219..=222) {
        return None;
    }
    let mut held = Vec::new();
    for m in mods.chars().filter(|m| *m != '-') {
        held.push(match m {
            'c' => 17,
            'a' => 18,
            'w' => 91,
            's' => 16,
            _ => return None,
        });
    }
    let code = match code {
        0 => None,
        n => Some(char::from_u32(n).filter(|c| !c.is_control())?),
    };
    Some((held, vk, code))
}

/// Keys that share their scan code with the number pad.
fn extended(vk: u16) -> bool {
    matches!(vk, 37..=40 | 46 | 91)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keys_of_our_keyboard() {
        assert_eq!(read("- 65 1092"), Some((vec![], 65, Some('ф'))));
        assert_eq!(read("cs 67 0"), Some((vec![17, 16], 67, None)));
        assert_eq!(read("- 13 0"), Some((vec![], 13, None)));
        for bad in ["", "- 65", "- 200 0", "x 65 0", "- 65 10", "- 65 0 1", "- 65 55296", "- 255 0"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
