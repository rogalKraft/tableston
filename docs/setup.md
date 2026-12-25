# Сборка и настройка

Готового установщика нет. Порядок ниже восстановлен по рабочей системе; на чистом ПК он целиком не проверялся.

## Что нужно

- Windows 11, установленная [USBCD](https://github.com/samuelgoestomars2607/USBCD)
- Rust и Visual Studio Build Tools
- JDK 17 или новее и Android SDK
- Node.js – для панели и виджетов
- PhoneBox – если нужна панель; Hex – если нужна диктовка

## Сборка

Мост, в папке `bridge`:

```powershell
cargo build --release                                  # tableston-bridge.exe и tableston.exe
cargo test --bin tableston-bridge                      # все тесты
cargo test --bin tableston-bridge only_web_addresses   # один тест
```

Приложение, в папке `android`:

```powershell
$env:ANDROID_HOME="$env:LOCALAPPDATA\Android\Sdk"
.\gradlew.bat --no-daemon assembleRelease testReleaseUnitTest
.\gradlew.bat --no-daemon testReleaseUnitTest --tests de.samuel.usbcd.CatchUpTest   # один класс
```

APK появляется в `android\app\build\outputs\apk\release\`. Если в пути к проекту есть буквы не из ASCII, например кириллица, то в `%LOCALAPPDATA%\Tableston-build\app\outputs\apk\release\`: иначе Java не находит классы тестов.

Без переменных `USBCD_KEYSTORE…` APK подписывается отладочным ключом этого ПК. Обновить приложение можно только сборкой с той же подписью.

## Настройка ПК

Рабочие файлы лежат в `%LOCALAPPDATA%\Tableston\`. Туда копируются `tableston-bridge.exe` и `tableston.exe`.

`bridge.json`:

```json
{
  "adb": "C:\\путь\\к\\adb.exe",
  "serial": "серийный номер планшета из adb devices",
  "package": "app.tableston",
  "version_code": 1013,
  "panel_port": 8766,
  "panel_pin": "SHA-256 сертификата PhoneBox, 64 шестнадцатеричных знака"
}
```

Поля `key`, `pin` и `ip` мост заполняет сам. **`key` – секрет**, этот файл нельзя публиковать.

`actions.json` – имя действия и команда с аргументами:

```json
{
  "dictate": ["C:\\путь\\к\\hex.com", "dictation", "toggle"],
  "extend": ["DisplaySwitch.exe", "3"]
}
```

В `%LOCALAPPDATA%\USBCD\usbcd.toml`:

```toml
adb_path = 'C:\Users\<имя>\AppData\Local\Tableston\tableston-bridge.exe'
android_package = "app.tableston"
```

Модель планшета, которую мост сообщает USBCD, записана в `bridge/src/shim.rs` (сейчас SM-T865).

## Первое подключение

1. Установить APK и включить на планшете отладку по USB.
2. Подключить кабель и запустить USBCD. По кабелю мост передаст планшету ключ и запомнит его сертификат.
3. Дальше кабель не обязателен: по Wi-Fi планшет находится сам. Отладка по Wi-Fi не нужна.

## Обновление

- **Приложение:** увеличить `versionCode` в `android/app/build.gradle.kts`, собрать, затем `tableston-bridge.exe update <файл.apk>`. Планшет должен разрешать Tableston установку приложений. Картинка пропадает примерно на 30 секунд.
- **Мост:** завершить `USBCD.exe` своего сеанса (службу USBCD не трогать), её `ffmpeg.exe` и `tableston-bridge.exe`, заменить файлы, снова запустить USBCD. Мост она запустит сама.

Журнал моста – `%LOCALAPPDATA%\Tableston\bridge.log`.

## Замер задержки

`tools/latency.ps1` измеряет время от касания до картинки. На Galaxy Tab S6 медиана составила 78–90 мс, по Wi-Fi и по кабелю почти одинаково.
