//! Русские тексты программы; ключ – английский текст из `tr(de, en)`. Чего здесь нет,
//! показывается по-английски.

pub fn text(en: &str) -> Option<&'static str> {
    TEXTS.iter().find(|(k, _)| *k == en).map(|(_, v)| *v)
}

#[rustfmt::skip]
const TEXTS: &[(&str, &str)] = &[
    // --- меню ---
    ("Show on tablet", "Показать на планшете"),
    ("Devices", "Устройства"),
    ("Send sound to tablet", "Передавать звук на планшет"),
    ("Touch and pen on the tablet", "Касания и перо на планшете"),
    ("Pen pressure", "Нажим пера"),
    ("Pen side button", "Боковая кнопка пера"),
    ("Info overlay on the tablet", "Показатели поверх картинки"),
    ("Turn tablet off and on with the PC screen", "Гасить планшет вместе с экраном ПК"),
    ("Tablet camera as webcam", "Камера планшета как веб-камера"),
    ("Camera for the webcam", "Камера для веб-камеры"),
    ("“Do not disturb” on the tablet while it is a monitor", "«Не беспокоить» на планшете, пока он монитор"),
    ("Tablet volume buttons control the tablet speakers", "Кнопки громкости планшета управляют его звуком"),
    ("Switch tablet back on", "Включить планшет снова"),
    ("Switch tablet off (picture and sound)", "Выключить планшет (картинка и звук)"),
    ("Picture quality", "Качество картинки"),
    ("Tablet brightness", "Яркость планшета"),
    ("Sound settings (choose Tableston Tablet Speakers) …", "Настройки звука (выбрать «Tableston Tablet Speakers») …"),
    ("Display settings …", "Настройки экранов …"),
    ("Open settings and log", "Открыть папку настроек и журнала"),
    ("Start automatically at sign-in", "Запускать при входе в Windows"),
    ("Check for updates automatically", "Проверять обновления"),
    ("Install update {v} …", "Установить обновление {v} …"),
    ("What's new in {v}?", "Что нового в {v}?"),
    ("About Tableston …", "О программе …"),
    ("About Tableston", "О программе Tableston"),
    ("Quit Tableston", "Закрыть Tableston"),
    ("Data saver (10 Mbit/s)", "Экономное (10 Мбит/с)"),
    ("Standard (automatic)", "Обычное (автоматически)"),
    ("High (40 Mbit/s)", "Высокое (40 Мбит/с)"),
    ("Maximum (constant quality, for powerful PCs)", "Максимальное (для мощных ПК)"),
    ("Lossless still images (exact colours, for powerful PCs)", "Неподвижная картинка без потерь (для мощных ПК)"),
    ("Soft (little force needed)", "Мягкий (достаточно лёгкого нажима)"),
    ("Linear (default)", "Обычный"),
    ("Firm (finer at light pressure)", "Жёсткий (точнее при лёгком нажиме)"),
    ("Right-click (default, also by clicking in the air)", "Правая кнопка мыши (обычно, работает и в воздухе)"),
    ("Eraser while held", "Ластик, пока нажата"),
    ("New:", "Новое:"),
    ("use as screen", "использовать как экран"),
    ("never use", "не использовать"),
    ("No devices connected yet", "Устройств пока нет"),
    ("Panel settings …", "Настройки панели …"),
    ("Install iCUE widget …", "Установить виджет iCUE …"),
    // --- виджеты ---
    ("iCUE widget", "Виджет iCUE"),
    ("Choose an iCUE widget", "Выберите виджет iCUE"),
    ("Widget installed", "Виджет установлен"),
    ("Swipe to the last page of the panel.", "Он на последней странице панели."),
    ("Widget not installed", "Виджет не установлен"),
    ("Install this widget? Widgets are programs by other people: only install those you trust.", "Установить этот виджет? Виджеты – это чужие программы, ставьте только те, которым доверяете."),
    ("It also wants to read the files listed above.\nYes – install and allow it\nNo – install without access to the files", "Он также хочет читать файлы, указанные выше.\nДа – установить и разрешить\nНет – установить без доступа к файлам"),
    // --- состояние ---
    ("Getting ready …", "Подготовка …"),
    ("Waiting for tablet (connect via USB-C)", "Жду планшет (первый раз – по кабелю USB-C)"),
    ("Connecting tablet …", "Подключаю планшет …"),
    ("Connected", "Подключено"),
    ("Tablet connected", "Планшет подключён"),
    ("Tablet disconnected", "Планшет отключён"),
    ("The tablet monitor has been removed.", "Монитор планшета убран."),
    ("Sound on the tablet: Sound settings →", "Звук на планшете: настройки звука →"),
    ("Tableston is running", "Tableston работает"),
    ("Menu: click the Tableston icon in the taskbar.", "Меню: щёлкните значок Tableston на панели задач."),
    ("Open log", "Открыть журнал"),
    ("Error – see log for details", "Ошибка, подробности в журнале"),
    ("Tableston: transmission failed", "Tableston: передача не удалась"),
    ("Retrying in 15 s. Details: menu → “Open settings and log”.", "Повторю через 15 с. Подробности: меню → «Открыть папку настроек и журнала»."),
    ("Security warning", "Предупреждение безопасности"),
    // --- подключение планшета ---
    ("No tablet found", "Планшет не найден"),
    ("Please connect the tablet via USB-C. The first time, tap “Build number” 7 times on the tablet and turn on “USB debugging” in the developer options. Samsung: turn off “Auto Blocker” and “Turn on automatically”.", "Подключите планшет кабелем USB-C. В первый раз нажмите на планшете 7 раз на «Номер сборки» и включите в параметрах разработчика «Отладка по USB». Samsung: выключите «Автоблокировку» и её автоматическое включение."),
    ("Allow USB debugging on the tablet", "Разрешите на планшете отладку по USB"),
    ("Tablet detected – please allow", "Планшет найден – разрешите подключение"),
    ("Android device detected", "Найдено устройство Android"),
    ("On the tablet, confirm “Allow USB debugging?” with “Always allow from this computer”.", "На планшете подтвердите отладку по USB и отметьте «Всегда разрешать с этого компьютера»."),
    ("To use it as a screen: confirm “Allow USB debugging?” on the device. Otherwise just ignore this.", "Чтобы использовать его как экран, подтвердите на нём отладку по USB. Если не нужно, ничего не делайте."),
    ("New device detected", "Новое устройство"),
    ("New device detected – confirm under “Devices” in the menu", "Новое устройство – подтвердите в меню «Устройства»"),
    ("Use it as a second screen? This installs the Tableston app on it.", "Использовать как второй экран? На него установится приложение Tableston."),
    ("Use as screen", "Использовать как экран"),
    ("Never for this device", "Никогда для этого устройства"),
    ("Device will not be used", "Устройство не используется"),
    ("You can change this anytime in the Tableston menu under “Devices”.", "Это можно изменить в меню Tableston, раздел «Устройства»."),
    // --- приложение на планшете ---
    ("Installing the Tableston app", "Устанавливаю приложение Tableston"),
    ("Updating the Tableston app", "Обновляю приложение Tableston"),
    ("Installing the Tableston app on the tablet …", "Устанавливаю приложение на планшет …"),
    ("One moment – the app is being transferred to the tablet.", "Минуту – приложение передаётся на планшет."),
    ("App installation failed", "Приложение не установилось"),
    ("The app could not be installed. Details: menu → “Open settings and log”.", "Не удалось установить приложение. Подробности: меню → «Открыть папку настроек и журнала»."),
    ("There is not enough free storage on the tablet to install the Tableston app. Please free up space in Settings under “Storage”, for example by deleting apps, photos or videos, and reconnect the tablet.", "На планшете не хватает места для приложения Tableston. Освободите память и подключите планшет заново."),
    ("The installed Tableston app does not match this version. Please uninstall it on the tablet and reconnect the tablet.", "Приложение на планшете от другой сборки. Удалите его на планшете и подключите планшет заново."),
    ("The tablet did not respond for 5 minutes. Please check for an open prompt on it and turn off “Auto Blocker” (Settings → Security and privacy → Auto Blocker), including “Turn on automatically”. Then reconnect the tablet.", "Планшет не отвечал 5 минут. Проверьте, нет ли на нём вопроса, и выключите «Автоблокировку» (Auto Blocker: Настройки → Безопасность и конфиденциальность) вместе с автоматическим включением. Затем подключите планшет заново."),
    ("The tablet did not respond for 5 minutes. Please check for an open prompt on it and reconnect the tablet.", "Планшет не отвечал 5 минут. Проверьте, нет ли на нём вопроса, и подключите его заново."),
    ("Samsung blocks the installation. Please turn off “Auto Blocker” (Settings → Security and privacy → Auto Blocker), including “Turn on automatically”, and reconnect the tablet.", "Samsung блокирует установку. Выключите «Автоблокировку» (Auto Blocker: Настройки → Безопасность и конфиденциальность) вместе с автоматическим включением и подключите планшет заново."),
    ("The tablet does not allow installing over USB. Please confirm any open prompt on the tablet and turn on “Install via USB” in the developer options if it exists. Then reconnect the tablet.", "Планшет не разрешает установку по USB. Подтвердите вопрос на планшете и включите «Установка через USB» в параметрах разработчика, если такой пункт есть. Затем подключите планшет заново."),
    ("Tablet connected – Tableston app missing", "Планшет подключён, но приложения нет"),
    ("Tableston app missing on the tablet", "На планшете нет приложения Tableston"),
    ("Please install the Tableston app on the tablet (run the Tableston setup again or Android Studio → Run).", "Установите приложение на планшет: запустите установщик Tableston ещё раз."),
    ("Tablet connected – display stopped", "Планшет подключён, показ остановлен"),
    ("Tablet display stopped", "Показ на планшете остановлен"),
    ("To continue: Tableston icon → “Show on tablet”, or open the Tableston app on the tablet.", "Чтобы продолжить: значок Tableston → «Показать на планшете» или откройте приложение на планшете."),
    ("The Tableston app on the tablet is outdated – please reconnect the tablet so it gets updated", "Приложение на планшете устарело – подключите планшет заново, и оно обновится"),
    ("The Tableston app on the tablet rejects the sign-in. Please close the app on the tablet and reconnect the tablet.", "Приложение на планшете не принимает подключение. Закройте его и подключите планшет заново."),
    ("Security warning: another app on the tablet pretends to be Tableston. Nothing was transmitted. Please check the tablet for unknown apps.", "Другое приложение на планшете выдаёт себя за Tableston. Ничего не передано. Проверьте, нет ли на планшете незнакомых приложений."),
    ("The Tableston app on the tablet does not respond – is the tablet unlocked?", "Приложение на планшете не отвечает – планшет разблокирован?"),
    // --- экран ---
    ("Tablet is not a separate screen yet", "Планшет пока не отдельный экран"),
    ("Windows is mirroring the display or only using the PC screen. “Extend displays” fixes this – like Windows key + P → Extend.", "Windows повторяет экран или использует только экран ПК. Это исправит «Расширить» – как Win + P."),
    ("The tablet shows a copy of the PC screen", "Планшет повторяет экран ПК"),
    ("Windows is mirroring the display (“Duplicate”). For a separate second screen: “Extend displays” – like Windows key + P → Extend.", "Windows повторяет экран. Для отдельного второго экрана выберите «Расширить» – как Win + P."),
    ("Extend displays", "Расширить"),
    ("Tableston: extending failed", "Tableston: расширить не удалось"),
    ("Please press Windows key + P and choose “Extend”.", "Нажмите Win + P и выберите «Расширить»."),
    ("Tablet cannot display the picture", "Планшет не может показать картинку"),
    ("None of this tablet's decoders can decode the picture from the PC, not even at a lower resolution. Details: menu → “Open settings and log”.", "Планшет не справляется с картинкой даже в меньшем разрешении. Подробности: меню → «Открыть папку настроек и журнала»."),
    ("Invalid display data from the tablet", "Планшет прислал неверные данные об экране"),
    ("The virtual monitor does not appear – check display_match in tableston.toml", "Виртуальный монитор не появился – проверьте display_match в tableston.toml"),
    ("The picture transmission (FFmpeg) keeps stopping – try encoder = \"software\" in tableston.toml", "Передача картинки (FFmpeg) всё время прерывается – попробуйте encoder = \"software\" в tableston.toml"),
    ("Tableston: cannot transmit the picture", "Tableston: не могу передать картинку"),
    ("The bundled FFmpeg version is too old. Please rebuild and reinstall the Tableston setup.", "Версия FFmpeg устарела. Установите Tableston заново."),
    ("FFmpeg is missing. Please run the Tableston setup again.", "Нет FFmpeg. Запустите установщик Tableston ещё раз."),
    ("Tableston: helper service missing", "Tableston: нет вспомогательной службы"),
    ("The Tableston helper service is not running – please run the Tableston setup again", "Вспомогательная служба Tableston не работает – запустите установщик ещё раз"),
    ("Security warning: another program pretends to be the Tableston helper service", "Чужая программа выдаёт себя за вспомогательную службу Tableston"),
    ("Turns the virtual tablet monitor on and off for Tableston. Accepts only fixed commands from the installed Tableston.exe.", "Включает и выключает виртуальный монитор планшета. Принимает только заданные команды от установленной Tableston.exe."),
    ("not found – Virtual Display Driver missing – run the Tableston setup again", "не найдено – нет драйвера экрана, запустите установщик Tableston ещё раз"),
    ("Virtual Display Driver not found in Device Manager – run the Tableston setup again", "Нет драйвера экрана в диспетчере устройств – запустите установщик Tableston ещё раз"),
    ("no tablet speaker found – VB-CABLE missing, run the Tableston setup again", "динамик планшета не найден – нет VB-CABLE, запустите установщик Tableston ещё раз"),
    ("Tablet switched off", "Планшет выключен"),
    ("Tablet switched off – menu → “Switch tablet back on”", "Планшет выключен – меню → «Включить планшет снова»"),
    // --- автозапуск ---
    ("Autostart turned on", "Автозапуск включён"),
    ("Tableston now starts automatically at sign-in.", "Tableston будет запускаться при входе в Windows."),
    ("Autostart turned off", "Автозапуск выключен"),
    ("Tableston no longer starts automatically at sign-in.", "Tableston больше не запускается при входе в Windows."),
    ("Autostart not possible", "Автозапуск не включился"),
    // --- веб-камера ---
    ("Webcam turned on", "Веб-камера включена"),
    ("Webcam turned off", "Веб-камера выключена"),
    ("Webcam not available", "Веб-камера недоступна"),
    ("Choose it as the camera in Teams, Discord, Zoom or the browser:", "Выберите её как камеру в Teams, Discord, Zoom или браузере:"),
    ("The tablet camera only runs while an app uses it.", "Камера планшета включена, только пока ей пользуется программа."),
    ("The Tableston camera has been removed from Windows.", "Камера Tableston убрана из Windows."),
    ("The Tableston camera could not be created", "Не удалось создать камеру Tableston"),
    ("This Windows version has no virtual cameras (Windows 11 or newer)", "В этой версии Windows нет виртуальных камер (нужна Windows 11)"),
    ("Camera access denied on the tablet", "На планшете запрещён доступ к камере"),
    ("For the webcam to show a picture: on the tablet, open Settings → Apps → Tableston → Permissions and allow Camera.", "Чтобы веб-камера работала, разрешите камеру на планшете: Настройки → Приложения → Tableston → Разрешения."),
    ("Front camera (selfie)", "Передняя камера"),
    ("Rear camera", "Задняя камера"),
    ("ultra-wide", "сверхширокая"),
    ("telephoto", "телефото"),
    ("Another program occupies the Tableston webcam connection. The webcam stays off. Please check for unknown programs.", "Другая программа заняла соединение веб-камеры. Она останется выключенной. Проверьте, нет ли незнакомых программ."),
    // --- о программе ---
    ("Tableston is free software under the GNU General Public License v3.0 or later. \
                 You may use, share and change it.", "Tableston – свободная программа под лицензией GNU GPL 3.0 или новее. Её можно использовать, передавать и изменять."),
    ("Tableston comes with no warranty, to the extent permitted by law.", "Программа предоставляется без гарантий, насколько это допускает закон."),
    ("Source code:", "Исходный код:"),
    ("Open the license texts (including the bundled components) now?", "Открыть тексты лицензий, в том числе вложенных программ?"),
];

#[cfg(test)]
mod tests {
    /// Опечатка в ключе незаметно оставила бы текст английским.
    #[test]
    fn every_key_is_a_text_of_the_program() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut all = String::new();
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            if f.file_name() != "russian.rs" {
                all += &std::fs::read_to_string(f.path()).unwrap().replace("\r\n", "\n");
            }
        }
        // продолжение строки "\" + отступ в исходнике не часть текста
        let all = all.replace("\\n", "\n").replace("\\\"", "\"");
        let join = |s: &str| s.split("\\\n").map(str::trim_start).collect::<String>();
        let all = join(&all);
        for (en, _) in super::TEXTS {
            assert!(all.contains(en), "нет в программе: {en}");
        }
    }
}
