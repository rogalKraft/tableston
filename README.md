<p align="center"><img src="installer/Tableston-logo.png" width="112" alt="Tableston"></p>

# Tableston

Android-планшет как второй сенсорный монитор ПК и настольная панель в одном приложении: по кабелю или по Wi-Fi.

*Tableston turns an Android tablet into a touch monitor for a Windows 11 PC plus a swipeable desk panel, over USB or Wi-Fi. One setup, one tray icon. Free software, GPL-3.0.*

## Что умеет

- **Монитор:** экран ПК на планшете с касаниями, пером и звуком. Переход между кабелем и Wi-Fi происходит сам, монитор в Windows при этом не пропадает.
- **Панель:** часы, музыка, датчики, кнопки и лимиты ИИ рядом с монитором или вместо него.
- **Виджеты iCUE:** каждый становится отдельной страницей панели, сам iCUE не нужен.
- **Домашний экран:** приложение работает как лаунчер, из него запускаются другие приложения.
- **Диктовка:** микрофон планшета, распознавание на ПК. Нужна отдельно установленная программа Hex.

## Установка

Готового файла для скачивания пока нет, установщик собирается одной командой: [сборка](docs/build.md).

1. Запустить `Tableston-Setup-<версия>.exe`. ADB, FFmpeg, PhoneBox и Node.js отдельно ставить не нужно.
2. На планшете включить «Отладку по USB» и один раз подключить кабель.
3. На ПК нажать «Использовать как экран». Приложение на планшет установится само.

Дальше кабель не обязателен. Настройки – в меню значка Tableston возле часов.

Проверено на Samsung Galaxy Tab S6 (SM-T865, Android 12) и Windows 11 с видеокартой NVIDIA. Других планшетов у меня не было.

## Документация

- [Сборка, настройки и журналы](docs/build.md)
- [Устройство](docs/architecture.md)
- [Виджеты iCUE](docs/widgets.md)

## На чём построен

Tableston не появился бы без этих проектов:

| Проект | Для чего здесь | Лицензия |
|---|---|---|
| [USBCD](https://github.com/samuelgoestomars2607/USBCD), Samuel E. Ramirez | основа программы для ПК и приложения: монитор, касания, перо, звук | GPL-3.0 |
| [PhoneBox](https://github.com/ersinkoc/phonebox), Ersin KOÇ | панель и её данные | MIT |
| [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) | виртуальный монитор в Windows | MIT |
| [FFmpeg](https://ffmpeg.org), сборка [BtbN](https://github.com/BtbN/FFmpeg-Builds) | захват и сжатие картинки | GPL-3.0 |
| [Android Platform-Tools](https://developer.android.com/tools/releases/platform-tools) | первое подключение по кабелю | условия Android SDK |
| [VB-CABLE](https://vb-audio.com/Cable/), VB-Audio | звук на планшете; загружается при установке, donationware | своя |
| [Space Grotesk](https://github.com/floriankarsten/space-grotesk) | шрифт | OFL-1.1 |
| Hex | диктовка, ставится отдельно | – |

Если Tableston пригодился, поддержите авторов этих проектов.

## Лицензия

[GPL-3.0](LICENSE). Tableston – изменённая версия USBCD (© 2026 Samuel E. Ramirez), изменения сделаны с декабря 2026 года. Тексты лицензий вложенных программ: [installer/THIRD-PARTY.txt](installer/THIRD-PARTY.txt).

Проект не связан с Corsair, Elgato, Samsung и авторами перечисленных программ. iCUE и Stream Deck – товарные знаки их владельцев.
