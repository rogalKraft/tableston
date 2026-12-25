# Tableston

Android-планшет как второй сенсорный монитор ПК и настольная панель в одном приложении: по кабелю или по Wi-Fi.

*Tableston turns an Android tablet into a touch monitor for a Windows PC plus a swipeable desk panel, over USB or Wi-Fi. It is a modified version (fork) of [USBCD](https://github.com/samuelgoestomars2607/USBCD) by Samuel E. Ramirez, licensed under GPL-3.0.*

## Что умеет

- **Монитор:** экран ПК на планшете с касаниями, пером и звуком. Переход между кабелем и Wi-Fi происходит сам, монитор в Windows при этом не пропадает.
- **Панель:** страницы PhoneBox рядом с монитором или вместо него. PhoneBox ставится отдельно, в репозиторий он не входит.
- **Домашний экран:** приложение работает как лаунчер, из него запускаются другие приложения Android.
- **Диктовка:** микрофон планшета, распознавание на ПК программой Hex (ставится отдельно).
- **Виджеты iCUE:** каждый виджет становится отдельной страницей панели, сам iCUE не нужен.

## Модули виджетов iCUE

| Модуль | Состояние |
|---|---|
| Sensors, Media, Notifications, FileSystem | работают; доступ к файлам только с `--allow-files` |
| Url | принимает только адреса http и https |
| Fps | имя активной программы; сам FPS только с запущенным RivaTuner Statistics Server |
| DeviceAction | нажатия посылаются командой `tableston-bridge dial <номер>` |
| StreamDeck | не подключается, виджет получает ответ «недоступно» |

Сетевые разрешения виджета показываются при установке, но не ограничиваются. Проверяйте чужие виджеты, прежде чем ставить.

## Состояние проекта

Личный проект, проверенный на одном планшете: Samsung Galaxy Tab S6 (SM-T865, Android 12) и Windows 11. Готового установщика нет, настройка ручная:

- на ПК нужна установленная USBCD, в её `usbcd.toml` параметры `adb_path` и `android_package` указывают на мост и приложение Tableston;
- настройки моста лежат в `%LOCALAPPDATA%\Tableston\bridge.json`, поля описаны в `bridge/src/main.rs`;
- модель планшета, которую мост сообщает USBCD, записана в `bridge/src/shim.rs`.

## Документация

- [Сборка и настройка](docs/setup.md)
- [Устройство](docs/architecture.md)
- [Виджеты iCUE](docs/widgets.md)

## Происхождение и лицензия

Основан на [USBCD](https://github.com/samuelgoestomars2607/USBCD) (© 2026 Samuel E. Ramirez); исходное описание сохранено в [README.usbcd.md](README.usbcd.md) ([Deutsch](README.de.md)). Изменения Tableston с декабря 2026 года: мост `bridge/`, среда виджетов `icue/`, страницы `panel/`, замер задержки `tools/` и доработка приложения `android/`. Папки `host/` и `installer/` взяты из USBCD.

Лицензия [GPL-3.0](LICENSE), как у USBCD. Кнопка поддержки на странице репозитория ведёт к автору USBCD.

Проект не связан с Corsair, Elgato и Samsung. iCUE и Stream Deck – товарные знаки их владельцев.
