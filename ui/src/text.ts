// Every text of the window. The key is the Russian text, the value the English one.
const EN: Record<string, string> = {
  'Главная': 'Home', 'Планшет': 'Tablet', 'Звук': 'Sound', 'Диктовка': 'Dictation', 'Панель': 'Panel', 'Виджеты': 'Widgets', 'Программа': 'Program',
  'Разделы': 'Sections',
  // home
  'подключён по кабелю': 'connected by cable', 'подключён по Wi-Fi': 'connected over Wi-Fi', 'не на связи': 'not connected', 'выключен': 'switched off',
  'Что показывает планшет': 'What the tablet shows', 'Монитор': 'Monitor', 'Вместе': 'Both', 'экран ПК': 'PC screen', 'панель': 'panel',
  'Экран': 'Screen', 'Отдельный': 'Separate', 'Копия ПК': 'Copy of the PC', 'Планшет – ещё один экран для окон': 'The tablet is one more screen for windows', 'Планшет повторяет экран ПК': 'The tablet repeats the PC screen',
  'Колонки ПК': 'PC speakers', 'Звук Windows идёт на планшет': 'Windows plays on the tablet', 'Звук Windows идёт в обычные колонки': 'Windows plays on the usual speakers',
  'Нет виртуального динамика. Установите Tableston ещё раз и отметьте звук.': 'The virtual speaker is missing. Run the Tableston setup again and tick the sound.',
  'Начать или закончить': 'Start or finish', 'Говорите, текст появится там, где стоит курсор': 'Speak, the text appears where the cursor is',
  'Выключить планшет': 'Switch the tablet off', 'Включить планшет': 'Switch the tablet on', 'Показать на планшете': 'Show on the tablet',
  // remote desktop
  'Экран занят удалённым рабочим столом': 'The screen is in the remote desktop', 'Пока вы работаете по удалённому рабочему столу, планшет не может быть монитором. Панель работает.': 'The tablet cannot be a monitor while you use a remote desktop. The panel works.',
  'Передать экран планшету': 'Hand the screen to the tablet', 'Удалённый стол отключится, программы останутся открытыми. ПК останется разблокированным.': 'The remote desktop disconnects, your programs stay open. The PC stays unlocked.', 'Передать': 'Hand over',
  'Звук сейчас идёт через удалённый рабочий стол.': 'Sound goes through the remote desktop right now.',
  'Возвращать экран планшету после удалённого стола': 'Give the screen back to the tablet after a remote desktop', 'Когда вы отключитесь, планшет снова станет монитором. ПК останется разблокированным.': 'When you disconnect, the tablet becomes a monitor again. The PC stays unlocked.',
  // first connection
  'Подключите планшет': 'Connect the tablet', 'В первый раз нужен кабель. Дальше хватит Wi-Fi.': 'The first time needs a cable. After that Wi-Fi is enough.',
  'Включите отладку по USB': 'Turn on USB debugging', 'На планшете: Настройки → Сведения о планшете → Сведения о ПО, 7 раз нажать «Номер сборки». Затем Параметры разработчика → «Отладка по USB».': 'On the tablet: Settings → About tablet → Software information, tap “Build number” 7 times. Then Developer options → “USB debugging”.',
  'Подключите кабель': 'Plug in the cable', 'Tableston увидит планшет сам.': 'Tableston finds the tablet by itself.', 'Разрешите отладку на планшете': 'Allow debugging on the tablet', 'Отметьте «Всегда разрешать с этого компьютера».': 'Tick “Always allow from this computer”.',
  'Подтвердите планшет здесь': 'Confirm the tablet here', 'На него установится приложение Tableston.': 'This installs the Tableston app on it.', 'Использовать как экран': 'Use as a screen', 'Не использовать': 'Do not use',
  'Новый планшет': 'New tablet', 'Планшет не на связи. Проверьте, что он включён и в той же сети Wi-Fi, или подключите кабель.': 'The tablet is out of reach. Check that it is on and in the same Wi-Fi network, or plug in the cable.',
  // tablet
  'Картинка': 'Picture', 'Качество': 'Quality', 'Экономное': 'Low', 'Обычное': 'Normal', 'Высокое': 'High', 'Максимум': 'Maximum', 'Максимум – для мощных ПК.': 'Maximum is for powerful PCs.',
  'Неподвижная картинка без потерь': 'Still pictures without loss', 'Точные цвета и чёткий текст, когда на экране ничего не движется.': 'Exact colours and sharp text while nothing moves.',
  'Яркость': 'Brightness', 'Показатели поверх картинки': 'Figures on top of the picture', 'Кадры в секунду и задержка.': 'Frames per second and delay.', 'Гасить вместе с экраном ПК': 'Go dark with the PC screen', '«Не беспокоить», пока планшет – монитор': '“Do not disturb” while the tablet is a monitor',
  'Касания и перо': 'Touch and pen', 'Управлять ПК с планшета': 'Control the PC from the tablet', 'Нажим пера': 'Pen pressure', 'Мягкий': 'Soft', 'Обычный': 'Normal', 'Жёсткий': 'Firm', 'Боковая кнопка пера': 'Pen side button', 'Правый щелчок': 'Right-click', 'Ластик': 'Eraser',
  'Управлять окнами администратора': 'Control windows with administrator rights', 'Установщики, диспетчер задач и подобные окна. При включении Windows спросит разрешение. Защита слабее: другие программы на ПК могут попытаться этим воспользоваться.': 'Setups, Task Manager and the like. Windows asks for permission when you turn it on. Weakens the protection: other programs on the PC could try to use it.',
  'Веб-камера': 'Webcam', 'Камера планшета как веб-камера': 'Tablet camera as a webcam', 'Работает, только пока ей пользуется программа.': 'Only runs while a program uses it.', 'Камера': 'Camera',
  'Устройства': 'Devices', 'Снятые с галочки планшеты Tableston не трогает.': 'Tableston leaves unticked tablets alone.', 'Настройки экранов Windows': 'Windows display settings',
  // sound
  'Куда идёт звук': 'Where the sound goes', 'Передавать звук на планшет': 'Send sound to the tablet', 'Выключите, если звук на планшете не нужен совсем.': 'Turn off if you never want sound on the tablet.', 'Кнопки громкости планшета': 'Volume keys of the tablet', 'Меняют громкость планшета в Windows.': 'Change the tablet volume in Windows.', 'Настройки звука Windows': 'Windows sound settings',
  // dictation
  'Включить': 'Turn on', 'Говорите вместо того, чтобы печатать': 'Speak instead of typing',
  'Речь распознаётся на этом ПК и никуда не отправляется. Работает с микрофоном ПК и с микрофоном планшета. Нужно около 600 МБ на диске.': 'Speech is recognised on this PC and sent nowhere. Works with the microphone of the PC and of the tablet. Needs about 600 MB of disk space.',
  'Включить диктовку': 'Turn on dictation', 'В этой копии Tableston нет диктовки. Установите Tableston ещё раз.': 'This copy of Tableston came without dictation. Run the Tableston setup again.',
  'Устанавливаю распознавание речи …': 'Installing speech recognition …', 'Загружаю модель …': 'Downloading the model …', 'МБ': 'MB',
  'Нажмите «Говорить», скажите что-нибудь и нажмите «Готово».': 'Press “Speak”, say something and press “Done”.', 'Текст появится здесь': 'The text appears here', 'Говорить': 'Speak', 'Готово': 'Done', 'Запустить': 'Start',
  'Распознавание': 'Recognition', 'Язык': 'Language', 'Определять самой': 'Detect', 'Модель': 'Model', 'Новая модель сначала загрузится, это делается один раз.': 'A new model is downloaded first, only once.',
  'Убирать оговорки': 'Leave out slips', 'Повторы и слова-паразиты не попадут в текст.': 'Repetitions and filler words stay out of the text.',
  'Клавиша и микрофон': 'Key and microphone', 'Клавиша': 'Key', 'Левый Alt': 'Left Alt', 'Правый Alt': 'Right Alt', 'Правый Ctrl': 'Right Ctrl', 'Как нажимать': 'How to press', 'Держать, пока говорю': 'Hold while speaking', 'Нажать и нажать': 'Press and press again',
  'Микрофон ПК': 'Microphone of the PC', 'Как в Windows': 'As in Windows', 'Звук начала и конца': 'Sound at start and end', 'Останавливать видео, пока говорю': 'Pause videos while I speak',
  'С планшета': 'From the tablet', 'Проведите от правого края и нажмите «Диктовка». Запись идёт с микрофона планшета, текст появляется на ПК там, где стоит курсор.': 'Swipe from the right edge and tap “Dictation”. The tablet records, the text appears on the PC where the cursor is.',
  'Словарь, правила и история': 'Vocabulary, rules and history', 'Открываются в окне Hex, на котором работает диктовка.': 'They open in the window of Hex, which does the dictation.',
  'Запускать и закрывать вместе с Tableston': 'Start and close together with Tableston', 'Проверить': 'Try it', 'Отменить запись': 'Discard the recording',
  'Редактор панели': 'Panel editor',
  // widgets
  'Минуту …': 'One moment …', 'Добавить виджет iCUE': 'Add an iCUE widget', 'Выберите файл .icuewidget или перетащите его сюда. Виджет станет отдельной страницей на планшете.': 'Choose an .icuewidget file or drop it here. The widget becomes a page of its own on the tablet.',
  'Установить этот виджет?': 'Install this widget?', 'Виджеты – это чужие программы. Ставьте только те, которым доверяете.': 'Widgets are programs by other people. Only install those you trust.', 'Установить': 'Install', 'Отмена': 'Cancel',
  'Связь с программами и устройствами': 'Connection to programs and devices', 'Виджет сможет обращаться к программам на этом ПК и к устройствам в домашней сети. Без этого он, скорее всего, не заработает.': 'The widget may talk to programs on this PC and to devices in the home network. Without this it will hardly work.',
  'Чтение файлов': 'Reading files', 'Только тех файлов и папок, которые виджет назвал при установке.': 'Only the files and folders the widget named when it was installed.',
  'Выбрать файл': 'Choose a file', 'Выбрана': 'Chosen', 'Убрать': 'Remove', 'Этот файл не открывается как картинка.': 'This file does not open as a picture.', 'Файл больше 32 МБ.': 'The file is larger than 32 MB.', 'Не получилось сохранить картинку.': 'The picture could not be saved.',
  'Страницы панели': 'Pages of the panel', 'Наши блоки и виджеты iCUE на одной сетке. Блоки добавляются и меняют размер в разделе «Панель».': 'Our own blocks and iCUE widgets on one grid. Blocks are added and resized in the Panel section.', 'Открыть редактор панели': 'Open the panel editor',
  'Место на панели': 'Place on the panel', 'Своя страница или блок рядом с часами, музыкой и другими.': 'A page of its own or a block next to the clock, music and others.', 'Изменить': 'Change', 'На свою страницу': 'To a page of its own', 'На свободное место': 'Into the free place', 'Блок на странице': 'A block on the page',
  'Нажмите на блок, чтобы разделить с ним место пополам. Размеры потом меняются в разделе «Панель».': 'Press a block to share its place. Sizes can be changed later in the Panel section.',
  'Часы': 'Clock', 'Мировое время': 'World clock', 'Музыка': 'Music', 'Лимиты ИИ': 'AI limits', 'Сеансы ИИ': 'AI sessions', 'Ярлыки': 'Shortcuts', 'Кнопки монитора': 'Monitor buttons', 'График': 'Chart', 'Датчики': 'Sensors', 'Процессы': 'Processes', 'Прогноз': 'Forecast', 'Погода': 'Weather', 'Календарь': 'Calendar', 'Дела': 'Agenda', 'Помидор': 'Pomodoro', 'Таймер': 'Timer', 'Заметка': 'Note', 'Список дел': 'Checklist', 'Фото': 'Photos', 'Свой блок': 'Custom block', 'Громкость': 'Volume',
  'Готовые виджеты': 'Ready-made widgets', 'Добавить': 'Add', 'Сцены, звук, эфир и запись с живой картинкой. Нужен OBS 28 или новее.': 'Scenes, sound, streaming and recording with a live picture. Needs OBS 28 or newer.',
  'Голосовой канал, кто говорит, микрофон, чат и звуки. Сначала включите Discord в разделе «Панель».': 'The voice channel, who is speaking, microphone, chat and sounds. Turn Discord on in the Panel section first.',
  'Добавить датчик': 'Add a sensor', 'Датчик': 'Sensor', 'Цвет': 'Colour',
  'Пока ни одного виджета.': 'No widgets yet.', 'Страница на планшете': 'A page on the tablet', 'Спрятан': 'Hidden',
  'Настроить': 'Settings', 'Настройки': 'Settings', 'Показывать на планшете': 'Show on the tablet', 'Удалить вместе с его данными?': 'Remove it together with its data?', 'Удалить': 'Remove', 'Удалить виджет': 'Remove widget',
  'Установлен старой версией Tableston и может не работать. Добавьте его файл ещё раз, настройки останутся.': 'Installed by an older Tableston, it may not work. Add its file once more, the settings stay.',
  'Пока не настраивается': 'Cannot be set yet', 'У этого виджета нет настроек.': 'This widget has no settings.',
  'Процессор, загрузка': 'Processor, load', 'Процессор, температура': 'Processor, temperature', 'Процессор, мощность': 'Processor, power', 'Видеокарта, загрузка': 'Graphics, load', 'Видеокарта, температура': 'Graphics, temperature', 'Видеокарта, мощность': 'Graphics, power', 'Видеокарта, вентилятор': 'Graphics, fan', 'Видеокарта, память': 'Graphics, memory', 'Память': 'Memory',
  // program
  'Запускать вместе с Windows': 'Start with Windows', 'Папка настроек и журналов': 'Folder with settings and logs', 'Открыть': 'Open', 'Версия': 'Version', 'приложение на планшете': 'app on the tablet',
  'Вышла версия': 'New version', 'Настройки останутся. Windows спросит разрешение на установку.': 'Your settings stay. Windows asks before it installs.', 'Обновить': 'Update', 'Сообщать о новых версиях': 'Tell me about new versions', 'Раз в день спрашивает GitHub. Без вашего согласия ничего не ставит.': 'Asks GitHub once a day. Installs nothing without your consent.',
  'Язык интерфейса': 'Language', 'Окно, панель и планшет.': 'Window, panel and tablet.',
  'Оформление': 'Look', 'Одно на окно, панель и меню планшета.': 'One for the window, the panel and the menus of the tablet.', 'Камин': 'Hearth', 'Сумерки': 'Dusk', 'Лён': 'Linen',
  'О программе': 'About', 'Свободная программа, лицензия GPL-3.0. Без гарантий.': 'Free software, licence GPL-3.0. No warranty.', 'Основана на': 'Based on', 'Исходный код': 'Source code',
  // test
  'Проверка связки ПК и планшета': 'Test this PC with this tablet', 'Две-три минуты планшет показывает тестовую картинку, а Tableston пробует все кодеки, размеры и качество и предлагает лучшее. Результат остаётся на этом ПК, пока вы сами его не отправите.': 'For two or three minutes the tablet shows a test picture while Tableston tries every codec, size and quality and proposes the best. The result stays on this PC until you send it yourself.',
  'От касания до картинки': 'From touch to picture', 'Весь путь: касание, ПК, кодирование, планшет.': 'The whole way: touch, PC, encoding, tablet.', 'не измерено': 'not measured',
  'Лучше всего': 'Best', 'Самая чёткая картинка, которая идёт плавно.': 'The sharpest picture that runs smoothly.', 'Плавно не получилось ни в одном варианте, этот ближе всех.': 'None of them ran smoothly, this one comes closest.', 'Применить': 'Use it', 'Применено': 'In use',
  'HEVC чётче, H.264 проще для слабых устройств. Не уверены – оставьте «Сам» или запустите проверку в разделе «Программа».': 'HEVC is sharper, H.264 is easier for weak devices. Not sure? Leave it on “Auto” or run the test under “Program”.', 'Сам': 'Auto',
  'Начать проверку': 'Start the test', 'Повторить': 'Run again', 'Идёт проверка': 'Testing', 'Не трогайте планшет, картинка вернётся сама.': 'Leave the tablet alone, the picture comes back by itself.', 'Сначала подключите планшет.': 'Connect the tablet first.',
  'Кодек': 'Codec', 'На планшете': 'On the tablet', 'Предел ПК': 'PC at most', 'Задержка': 'Delay', 'кадр/с': 'fps', 'мс': 'ms', 'не работает': 'does not work', 'процессор': 'processor',
  'Задержка – путь до планшета и декодирование, без кодирования на ПК.': 'Delay is the way to the tablet and decoding, without encoding on the PC.',
  'Скопировать отчёт': 'Copy the report', 'Скопировано': 'Copied', 'Отправить на GitHub': 'Send on GitHub', 'Посмотреть отчёт': 'Show the report',
  'Откроется страница GitHub с готовым текстом. Отчёт увидят все. В нём только модели, версии и замеры, без имён и адресов.': 'Opens a GitHub page with the text filled in. Everybody can see the report. It only holds models, versions and measurements, no names or addresses.',
  // general
  'Tableston не отвечает': 'Tableston does not answer', 'Программа закрыта или запускается. Окно оживёт само.': 'The program is closed or starting. This window comes back by itself.', 'Не получилось': 'That did not work',
};

// the bridge writes the chosen language into the page (bridge/src/language.rs)
export const language = document.documentElement.lang === 'en' ? 'en' : 'ru';
const russian = language === 'ru';
export const t = (s: string) => (russian ? s : (EN[s] ?? s));
