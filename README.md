<p align="center"><img src="docs/img/hero.jpg" alt="Tableston: окно программы на ПК и панель на планшете"></p>

<p align="center">
  <a href="https://github.com/rogalKraft/tableston/actions/workflows/check.yml"><img src="https://github.com/rogalKraft/tableston/actions/workflows/check.yml/badge.svg" alt="Проверка сборки"></a>
  <img src="https://img.shields.io/badge/%D0%9F%D0%9A-Windows%2011-b5623a" alt="ПК: Windows 11">
  <img src="https://img.shields.io/badge/%D0%BF%D0%BB%D0%B0%D0%BD%D1%88%D0%B5%D1%82-Android%2010%2B-b5623a" alt="Планшет: Android 10 или новее">
  <img src="https://img.shields.io/badge/%D1%8F%D0%B7%D1%8B%D0%BA%D0%B8-%D1%80%D1%83%D1%81%D1%81%D0%BA%D0%B8%D0%B9%20%C2%B7%20English-b5623a" alt="Языки: русский и английский">
  <a href="LICENSE"><img src="https://img.shields.io/badge/%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-GPL--3.0-b5623a" alt="Лицензия GPL-3.0"></a>
</p>

<p align="center">
  <b>Android-планшет или телефон как второй сенсорный экран ПК и настольная панель.</b><br>
  Один установщик, одно окно, кабель нужен только в первый раз.
</p>

<p align="center">
  <a href="https://github.com/rogalKraft/tableston/releases/latest"><img src="https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C-%D0%B4%D0%BB%D1%8F%20Windows%2011-f0a060?style=for-the-badge" alt="Скачать для Windows 11"></a>
</p>

<p align="center">
  <a href="#что-умеет">Что умеет</a> ·
  <a href="#установка">Установка</a> ·
  <a href="#если-не-работает">Если не работает</a> ·
  <a href="#как-устроен">Как устроен</a> ·
  <a href="#на-чём-построен">Авторы</a> ·
  <a href="#in-english">English</a>
</p>

## Что умеет

| | |
|---|---|
| 🖥️ **Монитор** | Отдельный экран Windows или копия основного: касания, перо с нажимом, звук |
| 🏠 **Панель** | Часы, погода, музыка, датчики, кнопки и лимиты ИИ рядом с монитором или вместо него |
| 🎙️ **Диктовка** | Говорите в микрофон ПК или планшета, текст появится там, где стоит курсор. Распознаёт ваш ПК |
| ⌨️ **Клавиатура** | Экранная клавиатура на планшете печатает на ПК: русская и английская, с Ctrl, Alt, Win и стрелками |
| 🧩 **Виджеты iCUE** | Перетащите файл `.icuewidget` в окно, и виджет станет страницей на планшете. Сам iCUE не нужен |
| 🛠️ **Свои виджеты** | Конструктор: датчики, часы, музыка, кнопки и картинки на сетке, без программирования |
| 📱 **Домашний экран** | Приложение может заменить лаунчер и запускать другие приложения |
| 📷 **Веб-камера** | Камера планшета в Discord, Zoom, OBS и браузере, до 1080p и 60 кадров |
| 📶 **Кабель или Wi-Fi** | Переход происходит сам, монитор в Windows при этом не пропадает |

<table>
  <tr>
    <td width="50%"><img src="docs/img/panel.jpg" alt="Главная страница панели: часы, погода, музыка, лимиты ИИ"><br><sub>Главная страница панели: часы, погода, музыка, лимиты ИИ</sub></td>
    <td width="50%"><img src="docs/img/dict.jpg" alt="Окно Tableston, раздел «Диктовка»"><br><sub>Диктовка: язык, модель, клавиша, микрофон</sub></td>
  </tr>
  <tr>
    <td><img src="docs/img/dusk.jpg" alt="Тема «Сумерки»"><br><sub>Тема «Сумерки»</sub></td>
    <td><img src="docs/img/linen.jpg" alt="Тема «Лён»"><br><sub>Тема «Лён»</sub></td>
  </tr>
</table>

Тема и язык (русский или английский) выбираются один раз, в разделе «Программа», и действуют в окне, на панели и на планшете.

## Установка

> [!NOTE]
> **[Скачать установщик](https://github.com/rogalKraft/tableston/releases/latest)**: файл `Tableston-Setup-<версия>.exe`. Он собран на серверах GitHub из кода этого репозитория, рядом лежат контрольная сумма `.sha256` и подпись для автообновления `.sig`.
>
> У программы пока нет платной подписи издателя, поэтому Windows может показать «Система Windows защитила ваш компьютер». Если файл скачан отсюда, нажмите «Подробнее» → «Выполнить в любом случае».

**Понадобится:** ПК с Windows 11, планшет или телефон с Android 10 или новее, USB-кабель для первого подключения и интернет, чтобы установщик загрузил драйвер звука.

1. **ПК.** Запустите `Tableston-Setup-<версия>.exe`. Больше ничего ставить не нужно. Перезагрузите ПК, если установщик попросит.
2. **Планшет.** Включите «Отладку по USB»: «Настройки» → «Сведения о планшете» → семь раз нажать на номер сборки, затем «Параметры разработчика».
3. **Кабель.** Соедините планшет с ПК и разрешите отладку на планшете.
4. **Окно Tableston.** Нажмите «Использовать как экран». Приложение на планшет установится само.

Кабель можно вынимать, дальше всё работает по Wi-Fi. Окно открывается щелчком по значку Tableston возле часов. О новой версии программа сообщит сама и обновится по кнопке.

**На планшете** проведите пальцем от правого края: там режимы «Панель», «Монитор» и «Вместе», диктовка, клавиатура и приложения.

## Если не работает

| Что случилось | Что сделать |
|---|---|
| Планшет не появляется при подключении кабеля | Проверьте «Отладку по USB» и разрешение на экране планшета. Некоторые кабели умеют только заряжать |
| По Wi-Fi «не на связи» | Откройте Tableston на планшете: пока экран погашен, связи нет. Планшет и ПК должны быть в одной сети |
| «Экран занят удалённым рабочим столом» | По RDP Windows не даёт использовать другие экраны. Нажмите «Передать экран планшету»: удалённый стол отключится, ПК останется разблокированным. Чтобы работать удалённо и с планшетом сразу, вместо RDP возьмите RustDesk или AnyDesk |
| Установщик или диспетчер задач не слушается касаний | Windows защищает окна администратора. Включите «Планшет» → «Управлять окнами администратора» |
| Нет звука на планшете | В окне: «Звук» → «Планшет». Если динамика нет в списке, запустите установщик ещё раз и отметьте звук |
| Диктовка молчит | В окне: «Диктовка». Там видно, чего не хватает, и есть поле для проверки |
| Что-то другое | «Программа» → «Папка настроек и журналов»: `tableston.log` и `bridge.log`. Приложите их к [сообщению об ошибке](https://github.com/rogalKraft/tableston/issues) |

> [!WARNING]
> В той же папке лежит `bridge.json` с секретным ключом планшета. Его никому не отправляйте.

**Где проверено:** Samsung Galaxy Tab S6 (SM-T865, Android 12) и ПК с Windows 11 и видеокартой NVIDIA. На других устройствах я не проверял.

## Как устроен

```mermaid
flowchart LR
  subgraph PC["ПК"]
    W["Окно<br>React"] --> B["Мост<br>Rust"]
    T["Tableston.exe<br>экран, звук, касания"] <--> B
    B <--> P["Панель и виджеты"]
    B <--> D["Диктовка"]
  end
  subgraph TAB["Планшет"]
    A["Приложение<br>Kotlin"]
  end
  B <-- "TLS: кабель или Wi-Fi" --> A
```

Картинка, звук, касания и данные панели идут между ПК и планшетом напрямую, по зашифрованному соединению. Ключ передаётся один раз, по кабелю.

| Документ | О чём |
|---|---|
| [Сборка, настройки и журналы](docs/build.md) | собрать установщик, где лежат файлы |
| [Устройство](docs/architecture.md) | части проекта, протокол, первое подключение |
| [Виджеты iCUE](docs/widgets.md) | что поддерживается, безопасность, командная строка |
| [Как написать виджет](docs/widget-dev.md) | чем Tableston отличается от iCUE, порядок работы |
| [Что нового](CHANGELOG.md) | изменения по версиям |

## На чём построен

Tableston не появился бы без этих проектов:

| Проект | Для чего здесь | Лицензия |
|---|---|---|
| [USBCD](https://github.com/samuelgoestomars2607/USBCD), Samuel E. Ramirez | основа программы для ПК и приложения: монитор, касания, перо, звук | GPL-3.0 |
| [PhoneBox](https://github.com/ersinkoc/phonebox), Ersin KOÇ | панель и её данные | MIT |
| [Hex](https://github.com/anomalyco/hex), Christopher Langton | распознавание речи для диктовки | MIT |
| [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) | виртуальный монитор в Windows | MIT |
| [FFmpeg](https://ffmpeg.org), сборка [BtbN](https://github.com/BtbN/FFmpeg-Builds) | захват и сжатие картинки | GPL-3.0 |
| [Android Platform-Tools](https://developer.android.com/tools/releases/platform-tools) | первое подключение по кабелю | условия Android SDK |
| [VB-CABLE](https://vb-audio.com/Cable/), VB-Audio | звук на планшете; загружается при установке, donationware | своя |
| [Space Grotesk](https://github.com/floriankarsten/space-grotesk) | шрифт | OFL-1.1 |

Если Tableston пригодился, поддержите авторов этих проектов.

## In English

Tableston turns an Android tablet or phone into a second touch screen and a desk panel for a Windows 11 PC, over USB or Wi-Fi.

- **Monitor:** a separate Windows display or a copy of the main one, with touch, pen and sound.
- **Panel:** clock, weather, music, sensors, keys, iCUE widgets and widgets you build yourself next to the monitor or instead of it.
- **Dictation:** speak into the PC or the tablet, the text appears at the cursor. Recognition runs on your PC.
- **Keyboard:** an on-screen keyboard on the tablet types on the PC, English and Russian.
- **Updates:** the program tells you about a new version and installs it when you agree.

**[Download the setup](https://github.com/rogalKraft/tableston/releases/latest).** It is built on GitHub from this repository and has no publisher signature yet, so Windows may show “Windows protected your PC”: choose More info → Run anyway. Run the setup, turn on USB debugging on the tablet, plug in the cable once and press “Use as a screen”. The interface is in English and Russian, switch it under Program → Language.

Tested with a Galaxy Tab S6 (Android 12) and an NVIDIA graphics card only.

## Лицензия

[GPL-3.0](LICENSE). Tableston – изменённая версия USBCD (© 2026 Samuel E. Ramirez), изменения сделаны с декабря 2026 года. Тексты лицензий вложенных программ: [installer/THIRD-PARTY.txt](installer/THIRD-PARTY.txt).

Проект не связан с Corsair, Elgato, Samsung и авторами перечисленных программ. iCUE и Stream Deck – товарные знаки их владельцев.
