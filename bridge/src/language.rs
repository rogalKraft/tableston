//! One language for everything: the window, the menu next to the clock, the panel and the app on
//! the tablet. Russian or English; "auto" follows Windows. The choice lives in language.txt,
//! which Tableston.exe reads too (host/src/i18n.rs).
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::time::Duration;

/// Names our panel comes with. Whatever the user has called differently stays as it is.
const NAMES: &[(&str, &str)] = &[
    ("Главная", "Home"),
    ("Монитор", "Monitor"),
    ("Лимиты ИИ", "AI quotas"),
    ("Сеансы", "Sessions"),
    ("Система", "System"),
    ("Процессы", "Processes"),
    ("Кнопки", "Shortcuts"),
    ("Музыка", "Music"),
    ("Фокус", "Focus"),
    ("Мир", "World"),
    ("Терминал", "Terminal"),
    ("Файлы", "Files"),
    ("Браузер", "Browser"),
    ("Калькулятор", "Calculator"),
    ("Настройки", "Settings"),
    ("Снимок экрана", "Snip"),
    ("Диспетчер задач", "Task Manager"),
    ("Без звука", "Mute"),
    ("Погасить экран", "Screen Off"),
    ("Заблокировать", "Lock"),
    ("Диктовка", "Dictation"),
    ("Отменить запись", "Cancel recording"),
    ("Клавиатура", "Keyboard"),
    ("Расширить", "Extend"),
    ("Дублировать", "Duplicate"),
    ("Звук: колонки", "Sound: speakers"),
    ("Звук: планшет", "Sound: tablet"),
    ("Звук: телефон", "Sound: phone"),
    ("Вставить снова", "Paste again"),
    ("Экраны", "Displays"),
    ("Пауза", "Pause"),
    ("Дальше", "Next"),
    ("Назад", "Previous"),
];

fn chosen() -> &'static str {
    match std::fs::read_to_string(crate::dir().join("language.txt")).unwrap_or_default().trim() {
        "ru" => "ru",
        "en" => "en",
        _ => "auto",
    }
}

fn now() -> &'static str {
    match chosen() {
        // SAFETY: takes nothing and only reads a setting; 0x19 = Russian in every country
        "auto" if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x19 } => "ru",
        "auto" => "en",
        one => one,
    }
}

pub fn russian() -> bool {
    now() == "ru"
}

/// For the window.
pub fn state() -> Value {
    json!({ "chosen": chosen(), "now": now() })
}

/// For the tablet.
pub fn line() -> String {
    format!("lang {}", now())
}

/// `<html lang>` tells a page which texts to show.
pub fn mark(page: &str) -> String {
    page.replacen("<html lang=\"ru\">", &format!("<html lang=\"{}\">", now()), 1)
}

pub async fn set(to: &str) -> Result<()> {
    if !matches!(to, "auto" | "ru" | "en") {
        bail!("no such language");
    }
    std::fs::write(crate::dir().join("language.txt"), to)?;
    crate::link::send(line()); // a tablet that is away learns it when it connects
    panel().await
}

/// After the start: the setup or an older version may have left the panel in another language.
pub async fn settle() {
    for _ in 0..60 {
        if crate::theme::version().await.is_some() {
            if let Err(e) = panel().await {
                crate::link::log(&format!("language of the panel: {e:#}"));
            }
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn panel() -> Result<()> {
    let config = crate::dir().join("panel").join("config.json");
    tokio::task::spawn_blocking(move || {
        // only write when there is something to change: the panel loads anew after every change
        let text = std::fs::read_to_string(&config)?;
        let before: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let mut after = before.clone();
        let phone = crate::link::is_phone();
        speak(&mut after, now(), phone);
        if after == before {
            return Ok(());
        }
        crate::widget::edit(&config, |cfg| {
            speak(cfg, now(), phone);
            Ok(())
        })
    })
    .await?
}

const TABLET: [(&str, &str); 2] = [("tp:PHONE", "ПЛАНШЕТ"), ("tp:This phone", "Этот планшет")];

fn speak(cfg: &mut Value, lang: &str, phone: bool) {
    if let Some(d) = cfg["display"].as_object_mut() {
        d.insert("language".into(), lang.into());
    }
    // PhoneBox speaks of a phone; its own way to correct a text, what the user has corrected stays
    for (key, text) in TABLET {
        if phone {
            // then it is right as it is
            if let Some(ru) = cfg["translations"]["ru"].as_object_mut().filter(|ru| ru.get(key).is_some_and(|t| t["text"] == text)) {
                ru.remove(key);
            }
            continue;
        }
        if !cfg["translations"].is_object() {
            cfg["translations"] = serde_json::json!({});
        }
        if !cfg["translations"]["ru"].is_object() {
            cfg["translations"]["ru"] = serde_json::json!({});
        }
        let ru = &mut cfg["translations"]["ru"];
        if ru[key].is_null() {
            ru[key] = serde_json::json!({ "text": text, "source": &key[3..], "shipped": null });
        }
    }
    let name = |v: &mut Value| {
        if let Some((ru, en)) = NAMES.iter().find(|(ru, en)| *v == *ru || *v == *en) {
            let (ru, en) = match (*en, phone) {
                ("Sound: tablet" | "Sound: phone", true) => (&"Звук: телефон", &"Sound: phone"),
                ("Sound: tablet" | "Sound: phone", false) => (&"Звук: планшет", &"Sound: tablet"),
                _ => (ru, en),
            };
            *v = if lang == "ru" { *ru } else { *en }.into();
        }
    };
    for key in cfg["shortcuts"].as_array_mut().into_iter().flatten() {
        if key.get("label").is_some() {
            name(&mut key["label"]);
        }
    }
    let theme = regex::Regex::new(r"const THEME = \{[^\n]*\};").expect("constant pattern");
    for page in cfg["pages"].as_array_mut().into_iter().flatten() {
        if page.get("title").is_some() {
            name(&mut page["title"]);
        }
        for w in page["widgets"].as_array_mut().into_iter().flatten().filter(|w| w["id"] == "ai-block") {
            // our own block, whole: older versions of it know one language only
            let Some(colours) = w["options"]["html"].as_str().and_then(|h| theme.find(h)).map(|m| m.as_str().to_string()) else { continue };
            let html = include_str!("../../panel/ai-block.html").replace("\r\n", "\n").replace("/*LANG*/", lang);
            w["options"]["html"] = html.replace("const THEME = {/*THEME*/};", &colours).into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back_without_touching_the_users_names() {
        let mut c = json!({
            "display": { "language": "auto", "theme": "umber" },
            "shortcuts": [{ "id": "mon-dictate", "label": "Диктовка" }, { "id": "x", "label": "Моя кнопка" }, { "id": "y" }, { "id": "mon-tablet", "label": "Звук: планшет" }],
            "pages": [
                { "id": "home", "title": "Home", "widgets": [{ "id": "ai-block", "options": { "swipe": true, "html": "<script>\nconst THEME = {\"t\":\"#fff\"};\nold()</script>" } }, { "id": "clock" }] },
                { "id": "p", "title": "Моё", "widgets": [] }
            ]
        });
        speak(&mut c, "en", false);
        assert_eq!((c["display"]["language"].as_str(), c["display"]["theme"].as_str()), (Some("en"), Some("umber")));
        assert_eq!((c["shortcuts"][0]["label"].as_str(), c["shortcuts"][1]["label"].as_str()), (Some("Dictation"), Some("Моя кнопка")));
        assert_eq!(c["shortcuts"][2], json!({ "id": "y" }));
        assert_eq!(c["translations"]["ru"]["tp:PHONE"]["text"], "ПЛАНШЕТ");
        assert_eq!((c["pages"][0]["title"].as_str(), c["pages"][1]["title"].as_str()), (Some("Home"), Some("Моё")));
        let html = c["pages"][0]["widgets"][0]["options"]["html"].as_str().unwrap().to_string();
        assert!(html.contains("const LANG = 'en';") && html.contains("const THEME = {\"t\":\"#fff\"};") && !html.contains("old()"));
        let english = c.clone();
        speak(&mut c, "ru", true);
        assert_eq!((c["shortcuts"][3]["label"].as_str(), c["translations"]["ru"].get("tp:PHONE")), (Some("Звук: телефон"), None));
        speak(&mut c, "ru", false);
        assert_eq!((c["pages"][0]["title"].as_str(), c["shortcuts"][0]["label"].as_str()), (Some("Главная"), Some("Диктовка")));
        speak(&mut c, "en", false);
        assert_eq!(c, english);
    }

    #[test]
    fn the_page_says_its_language() {
        assert!(mark(include_str!("../../ui/dist/index.html")).contains(&format!("<html lang=\"{}\">", now())));
        assert!(mark("<html lang=\"ru\">").len() == "<html lang=\"ru\">".len());
    }
}
