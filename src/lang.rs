//! Язык интерфейса. Исходные строки в коде русские, английские берутся из словаря.

use std::cell::Cell;

thread_local! {
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
}

/// Настройка языка: 0 = как в системе, 1 = русский, 2 = английский.
pub fn set(choice: i32) {
    let en = match choice {
        1 => false,
        2 => true,
        _ => unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3FF != 0x19 },
    };
    ENGLISH.with(|e| e.set(en));
}

pub fn english() -> bool {
    ENGLISH.with(|e| e.get())
}

/// Перевод строки. Незнакомые строки (названия программ, числа) возвращаются как есть.
pub fn tr<'a>(s: &'a str) -> &'a str {
    if !english() {
        return s;
    }
    WORDS.iter().find(|w| w.0 == s).map_or(s, |w| w.1)
}

const WORDS: &[(&str, &str)] = &[
    // Страницы
    ("Снег", "Snow"),
    ("Персонажи", "Characters"),
    ("Занятия", "Activities"),
    ("Праздник", "Holiday"),
    ("Приложения", "Apps"),
    ("Экраны", "Screens"),
    ("Система", "System"),
    ("Фразы", "Phrases"),
    // Снег
    ("Снегопад", "Snowfall"),
    ("Без него Клод уберёт остатки и будет просто гулять", "Without it Claude clears what is left and just wanders"),
    ("Сила снега", "Snow amount"),
    ("Сколько снежинок в воздухе", "How many flakes are in the air"),
    ("Скорость падения", "Falling speed"),
    ("Размер снежинок", "Flake size"),
    ("Сугробы внизу экрана", "Drifts at the bottom"),
    ("Самая большая высота", "Maximum height"),
    ("Сугробы на окнах", "Drifts on windows"),
    ("0 = снег на окнах не лежит", "0 = no snow stays on windows"),
    ("Метель", "Blizzard"),
    ("Сама налетает раз в 10-18 минут", "Comes on its own every 10-18 minutes"),
    ("Сейчас", "Start now"),
    ("Сосульки под окнами", "Icicles under windows"),
    ("Их можно сбивать снежками", "Knock them down with snowballs"),
    ("Снег на курсоре", "Snow on the cursor"),
    ("Когда мышь лежит без движения", "When the mouse stays still"),
    (" px", " px"),
    // Персонажи
    ("Мини-Клод", "Mini Claude"),
    ("Сколько друзей", "Friends"),
    ("Гуляют и играют вместе с ним", "They walk and play along"),
    ("Кого наряжаем", "Dress up"),
    ("Клод", "Claude"),
    ("Шапка", "Hat"),
    ("Новые лежат в подарках под ёлкой", "New ones are in the gifts under the tree"),
    ("Танцевать под музыку", "Dance to music"),
    ("Слышит только громкость, звук не записывает", "Hears only the volume, records nothing"),
    ("Цвет друга", "Friend's colour"),
    ("Размер", "Size"),
    ("Реплики", "Speech"),
    ("Короткие фразы в облачке", "Short lines in a bubble"),
    ("Реакция на вас", "Reacts to you"),
    ("Машет, когда вы вернулись, ночью чаще спит", "Waves when you return, sleeps more at night"),
    // Занятия
    ("Лепить снеговиков", "Build snowmen"),
    ("Слепить", "Build one"),
    ("Сколько снеговиков максимум", "Snowman limit"),
    ("Лишние, самые старые, рассыпаются. 0 = без снеговиков", "The oldest ones crumble. 0 = no snowmen"),
    ("Чистить снег лопатой", "Shovel the snow"),
    ("Почистить", "Shovel now"),
    ("Играть в снежки", "Snowball fights"),
    ("Отвечает на ваши броски и кидается с другом", "Throws back at you and plays with the friend"),
    ("Кататься на санках", "Sledding"),
    ("Кататься на коньках", "Ice skating"),
    ("Кататься на сноуборде", "Snowboarding"),
    ("С прыжками", "With jumps"),
    ("Кататься на ватрушке", "Snow tubing"),
    ("Стройка", "Building"),
    ("Строить крепость", "Build a fort"),
    ("Прячутся за ней от ваших снежков", "They hide behind it from your snowballs"),
    ("Построить", "Build"),
    ("Где строить", "Where to build"),
    ("Везде", "Anywhere"),
    ("Внизу", "Bottom"),
    ("На окнах", "Windows"),
    ("Экран для стройки", "Building screen"),
    ("Участок: начало", "Area start"),
    ("Для стройки внизу экрана, слева направо", "For building at the bottom, left to right"),
    ("Участок: конец", "Area end"),
    // Шапки
    ("Без шапки", "No hat"),
    ("Новогодний колпак", "Santa hat"),
    ("Ушанка", "Ushanka"),
    ("Корона", "Crown"),
    ("Наушники", "Headphones"),
    ("Вязаная шапка", "Beanie"),
    ("Цилиндр", "Top hat"),
    ("Оленьи рога", "Antlers"),
    ("Праздничный колпачок", "Party hat"),
    // Подарки и обновления
    ("Подарок дня", "Daily gift"),
    ("Сегодняшний уже открыт, завтра будет новый", "Today's is open, a new one comes tomorrow"),
    ("Можно и нажать на подарки под ёлкой", "Or click the gifts under the tree"),
    ("Открыть", "Open"),
    ("Завтра будет ещё!", "More tomorrow!"),
    ("Новая шапка:", "New hat:"),
    ("Все шапки собраны, держи салют!", "All hats found, enjoy the fireworks!"),
    ("О программе", "About"),
    ("Фан-проект, не продукт Anthropic", "Fan project, not an Anthropic product"),
    ("Вышла новая версия", "A new version is out"),
    ("Вышла новая версия! Она в меню", "A new version is out! See the menu"),
    ("У вас последняя версия", "You have the latest version"),
    ("Проверяю...", "Checking..."),
    ("Не получилось проверить, попробуйте позже", "Could not check, try again later"),
    ("Ещё не проверялось", "Not checked yet"),
    ("Скачать", "Download"),
    ("Проверить", "Check"),
    ("Скачать новую версию", "Download the new version"),
    ("Сообщать о новых версиях", "Tell me about new versions"),
    ("При запуске и раз в день смотрит номер на GitHub", "Checks the number on GitHub at start and daily"),
    ("Страница проекта", "Project page"),
    // Праздник
    ("Гирлянда на окнах", "Lights on windows"),
    ("Висит над окном и не закрывает вкладки", "Hang above the window, never cover tabs"),
    ("Ёлка", "Christmas tree"),
    ("Персонажи её наряжают, подарки копятся", "The characters decorate it, gifts pile up"),
    ("Разобрать", "Take down"),
    ("Место ёлки", "Tree position"),
    ("Слева направо", "Left to right"),
    ("Отсчёт до Нового года", "New Year countdown"),
    ("После праздника выключится сам", "Turns itself off after the holiday"),
    ("Место отсчёта", "Countdown position"),
    ("Салют в полночь", "Midnight fireworks"),
    ("Показать", "Preview"),
    ("Не мешать приложениям", "Stay out of the way"),
    ("Прятать ёлку и отсчёт, если внизу открыто окно", "Hide the tree and countdown behind open windows"),
    ("Где праздник", "Holiday screen"),
    ("Ёлка, отсчёт и салют", "Tree, countdown and fireworks"),
    ("Экран 1", "Screen 1"),
    ("Экран 2", "Screen 2"),
    ("Экран 3", "Screen 3"),
    ("Экран 4", "Screen 4"),
    ("Все", "All"),
    // Приложения
    ("Снег поверх развёрнутых окон", "Snow over maximized windows"),
    ("Если экран целиком закрыт приложениями", "When apps cover the whole screen"),
    ("Сугробы поверх развёрнутых окон", "Drifts over maximized windows"),
    ("Снег, снеговики и снежки внизу экрана", "Snow, snowmen and snowballs at the bottom"),
    ("Добавить приложение", "Add an app"),
    ("Для него будет своё правило", "It gets its own rule"),
    ("Из открытых", "Running"),
    ("Рабочий стол", "Desktop"),
    ("Файл...", "File..."),
    ("Добавить", "Add"),
    ("Идёт", "Falls"),
    ("Копится", "Piles up"),
    ("Нет", "None"),
    // Экраны
    ("Экран 1 (основной)", "Screen 1 (main)"),
    ("Снег и персонажи на этом экране", "Snow and characters on this screen"),
    ("Кучка снежков", "Snowball pile"),
    ("Три готовых снежка внизу", "Three ready snowballs at the bottom"),
    ("Место снежков", "Pile position"),
    ("Экран для снежков", "Snowball screen"),
    // Система
    ("Язык", "Language"),
    ("Авто", "Auto"),
    ("Русский", "Русский"),
    ("Режим стрима", "Stream mode"),
    ("Снег видите только вы: в записи и трансляции его нет", "Only you see the snow, recordings and streams do not"),
    ("Запускать вместе с Windows", "Start with Windows"),
    ("Экономный режим", "Eco mode"),
    ("Меньше кадров и снежинок", "Fewer frames and flakes"),
    ("Выкл", "Off"),
    ("От батареи", "On battery"),
    ("Всегда", "Always"),
    ("Прятаться в играх и видео", "Hide in games and videos"),
    ("Когда приложение на весь экран", "When an app is full screen"),
    ("Пауза", "Pause"),
    ("Временно убрать всё с экрана", "Hide everything for a while"),
    ("Убрать весь снег", "Clear all snow"),
    ("Сугробы, снеговики и сосульки", "Drifts, snowmen and icicles"),
    ("Убрать", "Clear"),
    ("Настройки по умолчанию", "Default settings"),
    ("Сбросить", "Reset"),
    ("Закрыть MiniClaude", "Quit MiniClaude"),
    ("Выход", "Quit"),
    // Фразы
    ("Говорить", "Talk"),
    ("Общий выключатель реплик", "Turns all speech on or off"),
    ("Только мои фразы", "Only my phrases"),
    ("Иначе ваши звучат вперемешку с обычными", "Otherwise yours are mixed with the built-in ones"),
    ("Напишите фразу и нажмите Enter", "Type a phrase and press Enter"),
    // Меню и окна
    ("Настройки...", "Settings..."),
    ("Попросить Клода слепить снеговика", "Ask Claude to build a snowman"),
    ("Попросить Клода почистить снег", "Ask Claude to shovel the snow"),
    ("Попросить Клода построить крепость", "Ask Claude to build a fort"),
    ("Попросить друга построить крепость", "Ask the friend to build a fort"),
    ("Крепость готова!", "The fort is ready!"),
    ("К обороне!", "Take cover!"),
    ("Моя крепость!", "My fort!"),
    ("Стена пала!", "The wall is down!"),
    ("Попросить друга слепить снеговика", "Ask the friend to build a snowman"),
    ("Попросить друга почистить снег", "Ask the friend to shovel the snow"),
    ("Снег на рабочем столе", "Snow on your desktop"),
    ("MiniClaude: настройки", "MiniClaude: settings"),
    ("MiniClaude: выберите программу", "MiniClaude: choose a program"),
    ("Программы и ярлыки", "Programs and shortcuts"),
    ("Проводник", "File Explorer"),
    ("Терминал", "Terminal"),
    ("Приложения Windows", "Windows apps"),
    ("Яндекс Браузер", "Yandex Browser"),
    // Реплики персонажей
    ("Эй, холодно!", "Hey, that's cold!"),
    ("Ай!", "Ouch!"),
    ("Попал!", "Good shot!"),
    ("Ну держись!", "Oh, it's on!"),
    ("Прямо в меня!", "Right at me!"),
    ("Мне нравится!", "I like that!"),
    ("Привет!", "Hi!"),
    ("Хи-хи", "Hee hee"),
    ("Ещё!", "More!"),
    ("Готово!", "Done!"),
    ("Смотри, какой!", "Look at him!"),
    ("Красавец вышел", "What a beauty"),
    ("Чисто!", "All clean!"),
    ("Фух, убрал", "Phew, done"),
    ("Порядок!", "Neat and tidy!"),
    ("Тут помешаю", "I'd be in the way"),
    ("Не здесь", "Not here"),
    ("Тут снега нет", "No snow here"),
    ("Здесь не из чего", "Nothing to build with"),
    ("С возвращением!", "Welcome back!"),
    ("О, ты вернулся!", "Oh, you're back!"),
    ("Я скучал!", "I missed you!"),
    ("Уже поздно...", "It's late..."),
    ("Пора спать", "Time to sleep"),
    ("Зеваю...", "Yawn..."),
    ("Юху!", "Woohoo!"),
    ("Ещё разок!", "One more time!"),
    ("Вот это скорость!", "So fast!"),
    ("Красиво!", "Pretty!"),
    ("Сюда шарик", "A bauble goes here"),
    ("Блестит!", "Shiny!"),
    ("Люблю зиму", "I love winter"),
    ("Как дела?", "How are you?"),
    ("Скоро Новый год!", "New Year is coming!"),
    ("Хочу какао", "I want cocoa"),
    ("Слепим снеговика?", "Build a snowman?"),
    ("Снежок?", "Snowball?"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Русские строковые литералы файла, кроме комментариев и тестов.
    fn literals(src: &str) -> Vec<String> {
        let code = src.split("#[cfg(test)]").next().unwrap();
        let mut out = Vec::new();
        for line in code.lines() {
            let mut rest = line.trim_start();
            if rest.starts_with("//") {
                continue;
            }
            while let Some(i) = rest.find('"') {
                // Комментарий в конце строки.
                if rest[..i].contains("// ") {
                    break;
                }
                let Some(j) = rest[i + 1..].find('"') else { break };
                let s = &rest[i + 1..i + 1 + j];
                if s.chars().any(|c| ('а'..='я').contains(&c.to_lowercase().next().unwrap()) || c == 'ё') {
                    out.push(s.to_string());
                }
                rest = &rest[i + j + 2..];
            }
        }
        out
    }

    #[test]
    fn every_russian_string_is_translated() {
        // Эти строки собираются по языку в самом коде.
        let special = ["До Нового года {days}{h:02}:{m:02}:{s:02}", "{d} дн. ", "С Новым {y} годом!", "Экран {i}", "Программы и ярлыки\\0*.exe;*.lnk\\0"];
        let files = [include_str!("ui.rs"), include_str!("main.rs"), include_str!("settings.rs"), include_str!("pick.rs"), include_str!("world.rs"), include_str!("world/fest.rs"), include_str!("world/fort.rs"), include_str!("world/hats.rs"), include_str!("update.rs")];
        let mut missing = Vec::new();
        for s in files.iter().flat_map(|f| literals(f)) {
            if !special.contains(&s.as_str()) && !WORDS.iter().any(|w| w.0 == s) {
                missing.push(s);
            }
        }
        assert!(missing.is_empty(), "нет перевода: {missing:#?}");
        for (i, w) in WORDS.iter().enumerate() {
            assert!(!WORDS[..i].iter().any(|x| x.0 == w.0), "повтор: {}", w.0);
            let cyr = w.1.chars().any(|c| ('а'..='я').contains(&c));
            assert!(!cyr || w.0 == "Русский", "русский текст в переводе: {}", w.1);
        }
    }

    #[test]
    fn switches_language() {
        set(2);
        assert_eq!((tr("Снег"), tr("Opera GX")), ("Snow", "Opera GX"));
        set(1);
        assert_eq!(tr("Снег"), "Снег");
    }
}
