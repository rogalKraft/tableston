# Сборка, настройки и журналы

## Установщик одной командой

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

Результат: `installer\Output\Tableston-Setup-<версия>.exe`. Нужны Rust и Visual Studio Build Tools, JDK 17 или новее и Android SDK, Node.js, Inno Setup 6.6 или новее. На ПК, где Tableston только работает, ничего из этого не требуется.

Чужие программы (FFmpeg, adb, драйвер монитора, PhoneBox) сценарий загружает один раз и сверяет с `installer\deps.lock.json`.

Версия программы задаётся в `host/Cargo.toml`, номер сборки приложения – `versionCode` в `android/app/build.gradle.kts`, а видимую версию приложение берёт у программы. Если в установщике приложение новее, чем на планшете, Tableston обновит его сам.

APK подписывается отладочным ключом того ПК, на котором собран. Обновить приложение можно только сборкой с тем же ключом, поэтому `%USERPROFILE%\.android\debug.keystore` стоит сохранить.

## Выпуск на GitHub

`.github/workflows/release.yml` собирает установщик на серверах GitHub.

1. Поднимите версию в `host/Cargo.toml` и опишите её в `CHANGELOG.md` под заголовком `## <версия>`: этот текст станет описанием выпуска.
2. Отправьте тег `v<версия>`. Через некоторое время в Releases появится черновик с установщиком и его контрольной суммой.
3. Проверьте установщик и опубликуйте черновик кнопкой «Publish release».

Кнопка «Run workflow» в Actions собирает установщик без выпуска, файл лежит в результатах запуска.

Приложение подписывается ключом из секрета `ANDROID_KEYSTORE` (Settings → Secrets and variables → Actions). Это `debug.keystore` в base64, скопировать его в буфер обмена можно так:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("$env:USERPROFILE\.android\debug.keystore")) | Set-Clipboard
```

Сборка сверяет отпечаток ключа и останавливается, если он другой: такое обновление планшеты не примут.

Второй секрет, `UPDATE_KEY`, подписывает установщик для автообновления. Это закрытый ключ ECDSA P-256 в виде PEM, открытая часть встроена в программу (`host/assets/update-key.pub`). `tools/sign-update.js` кладёт рядом с установщиком файл `.sig`. Без верной подписи программа обновление не запустит.

**Оба ключа храните и вне GitHub: прочитать секреты обратно нельзя.** Потеряв их, выпустить обновление для уже установленных программ не получится. Это не подпись издателя для Windows, предупреждение SmartScreen она не убирает.

## Отдельные части

```powershell
# в папке host или bridge
cargo build --release
cargo test
cargo test --bin tableston-bridge only_web_addresses   # один тест, в bridge

# в папке ui; мост вшивает ui\dist, поэтому страницы собираются до него
npm ci
npm run build
npm run dev          # страницы без пересборки, ответы даёт работающий Tableston

# в папке android
$env:ANDROID_HOME="$env:LOCALAPPDATA\Android\Sdk"
.\gradlew.bat --no-daemon assembleRelease testReleaseUnitTest
.\gradlew.bat --no-daemon testReleaseUnitTest --tests de.samuel.usbcd.CatchUpTest   # один класс
```

APK появляется в `android\app\build\outputs\apk\release\`, а если в пути к проекту есть буквы не из ASCII, то в `%LOCALAPPDATA%\Tableston-build\app\outputs\apk\release\`.

`installer\make-icons.ps1` заново рисует значки, нужен только после изменения знака.

## Файлы настроек

Всё лежит в `%LOCALAPPDATA%\Tableston\` и создаётся само:

| Файл | Что в нём |
|---|---|
| `tableston.toml` | монитор, звук, перо, известные устройства |
| `bridge.json` | связь с планшетом. **Содержит секретный ключ, не публикуйте** |
| `actions.json` | необязательный: свои команды для кнопок |
| `theme.txt`, `language.txt` | выбранные тема и язык |
| `widgets.json`, `widgets\`, `widget-data\` | что разрешено виджетам, их файлы и данные |
| `panel\` | панель |
| `tableston.log`, `bridge.log` | журналы |

`actions.json` заменяет или дополняет встроенные команды: `{ "имя": ["C:\\путь\\программа.exe", "аргумент"] }`.

Подробный отчёт о системе собирает «Tableston – диагностика» в меню «Пуск».

## Обновление приложения вручную

```powershell
& "$env:ProgramFiles\Tableston\tableston-bridge.exe" update <файл.apk>
```

Планшет должен разрешать Tableston установку приложений. Картинка пропадёт примерно на 30 секунд.

## Замер задержки

`tools\latency.ps1` измеряет время от касания до картинки. На Galaxy Tab S6 медиана составила 78–90 мс, по Wi-Fi и по кабелю почти одинаково.
