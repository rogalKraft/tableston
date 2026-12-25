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
  'Начать или закончить': 'Start or finish', 'Говорите, текст появится там, где стоит курсор': 'Speak, the text appears where the cursor is', 'Программа Hex не установлена': 'The program Hex is not installed',
  'Выключить планшет': 'Switch the tablet off', 'Включить планшет': 'Switch the tablet on', 'Показать на планшете': 'Show on the tablet',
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
  'Веб-камера': 'Webcam', 'Камера планшета как веб-камера': 'Tablet camera as a webcam', 'Работает, только пока ей пользуется программа.': 'Only runs while a program uses it.', 'Камера': 'Camera',
  'Устройства': 'Devices', 'Снятые с галочки планшеты Tableston не трогает.': 'Tableston leaves unticked tablets alone.', 'Настройки экранов Windows': 'Windows display settings',
  // sound
  'Куда идёт звук': 'Where the sound goes', 'Передавать звук на планшет': 'Send sound to the tablet', 'Выключите, если звук на планшете не нужен совсем.': 'Turn off if you never want sound on the tablet.', 'Кнопки громкости планшета': 'Volume keys of the tablet', 'Меняют громкость планшета в Windows.': 'Change the tablet volume in Windows.', 'Настройки звука Windows': 'Windows sound settings',
  // dictation, panel, widgets: short until their stage
  'Диктовка с Tableston': 'Dictation with Tableston', 'Запускать и закрывать вместе с Tableston': 'Start and close together with Tableston', 'Проверить': 'Try it', 'Отменить запись': 'Discard the recording',
  'С планшета: проведите от правого края и нажмите «Диктовка».': 'From the tablet: swipe from the right edge and tap “Dictation”.',
  'Редактор панели': 'Panel editor',
  // program
  'Запускать вместе с Windows': 'Start with Windows', 'Папка настроек и журналов': 'Folder with settings and logs', 'Открыть': 'Open', 'Версия': 'Version', 'приложение на планшете': 'app on the tablet',
  'О программе': 'About', 'Свободная программа, лицензия GPL-3.0. Без гарантий.': 'Free software, licence GPL-3.0. No warranty.', 'Основана на': 'Based on', 'Исходный код': 'Source code',
  // general
  'Tableston не отвечает': 'Tableston does not answer', 'Программа закрыта или запускается. Окно оживёт само.': 'The program is closed or starting. This window comes back by itself.', 'Не получилось': 'That did not work',
};

const russian = /^ru/i.test(navigator.language);
document.documentElement.lang = russian ? 'ru' : 'en';
export const t = (s: string) => (russian ? s : (EN[s] ?? s));
