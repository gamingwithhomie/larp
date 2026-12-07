//! Text for the classic F10 controls tab. English is the fallback until a
//! translation for this tab is available in another language.
use std::fmt::Display;

pub(super) fn lookup(key: &str) -> Option<&'static str> {
    let (en, ru) = match key {
        "action" => (
            "action",
            "действие",
        ),
        "bind.bound" => (
            "Bound {0} → {1} (saved to {2}).",
            "{0} → {1}. Файл: {2}",
        ),
        "bind.cancelled" => (
            "Rebind cancelled.",
            "Назначение клавиши отменено.",
        ),
        "bind.cleared" => (
            "Cleared {0} (saved to {1}).",
            "Привязка снята: {0}. Файл: {1}",
        ),
        "cancel" => (
            "cancel",
            "отмена",
        ),
        "center.about" => (
            "Vehicle camera auto-center: on (stock), auto (1.5s mouse hold), or off (F8 cycles live when hooked).",
            "«Вкл» оставляет поведение игры, «авто» возвращает камеру через 1,5 с после движения мышью, «выкл» отключает центровку. F8 меняет режим на ходу, если функция активна.",
        ),
        "center.auto" => (
            "auto (1.5s)",
            "авто (1,5 с)",
        ),
        "center.label" => (
            "Vehicle auto-center",
            "Центровка камеры за рулём",
        ),
        "choose" => (
            "choose...",
            "выбрать…",
        ),
        "effect.bind" => (
            "Default: {0}. Applies immediately and updates controls.ini (keycap prompts update on restart).",
            "По умолчанию: {0}. Привязка действует сразу. Значки клавиш обновятся после перезапуска.",
        ),
        "effect.capture" => (
            "Press any keyboard key or Mouse3/4/5 to bind. Esc cancels; Delete clears the binding.",
            "Нажми клавишу или Mouse3/4/5. Esc отменяет выбор, Delete удаляет привязку.",
        ),
        "effect.now" => (
            "Applies immediately and updates controls.ini. Hotkeys while captured: [ / ] adjust sensitivity.",
            "Действует сразу и сохраняется в controls.ini. Клавиши [ и ] меняют чувствительность.",
        ),
        "enabled.about" => (
            "Enable PC mouse & keyboard input (controllers still work; LARP_CONTROLS=pad locks off).",
            "Включает клавиатуру и мышь. Геймпад продолжит работать. LARP_CONTROLS=pad блокирует этот переключатель.",
        ),
        "enabled.label" => (
            "Mouse & keyboard",
            "Клавиатура и мышь",
        ),
        "file" => (
            "File: {0}",
            "Файл: {0}",
        ),
        "hints.browse" => (
            "Up/Down move  Left/Right tab  Enter edit/rebind  Esc close  F10 hide",
            "↑/↓ — строка   ←/→ — вкладка   Enter — изменить   Esc/F10 — закрыть",
        ),
        "hints.capture" => (
            "Press new key/Mouse3-5   Esc cancel   Delete clear",
            "Клавиша/Mouse3–5 — назначить   Esc — отмена   Delete — убрать",
        ),
        "intro" => (
            "Live Mouse & Keyboard settings (saved to controls.ini).",
            "Настройки клавиатуры и мыши сохраняются в controls.ini.",
        ),
        "invert_y.about" => (
            "Invert vertical mouse camera look.",
            "Меняет направление движения камеры вверх и вниз.",
        ),
        "invert_y.label" => (
            "Invert mouse Y",
            "Инверсия по вертикали",
        ),
        "listening" => (
            "listening",
            "ожидание",
        ),
        "none" => (
            "none",
            "нет",
        ),
        "preset" => (
            "preset",
            "профиль",
        ),
        "press_key" => (
            "[ Press key... ]",
            "[ Нажми клавишу… ]",
        ),
        "profile.about" => (
            "Classic PC is the default. Shift runs, Ctrl crouches, and middle click switches panels while Tab is held. Picking a preset replaces every binding.",
            "Классический профиль: Shift — бег, Ctrl — присесть, средняя кнопка мыши при зажатом Tab — смена вкладок. Готовый профиль заменяет все привязки.",
        ),
        "profile.classic" => (
            "Classic PC (default)",
            "Классический (стандарт)",
        ),
        "profile.custom" => (
            "Custom",
            "Свой",
        ),
        "profile.label" => (
            "Controls profile",
            "Профиль управления",
        ),
        "profile.modern" => (
            "Modern PC",
            "Современный",
        ),
        "rebind" => (
            "rebind",
            "привязка",
        ),
        "reset.about" => (
            "Reset to the Classic PC layout and default mouse settings.",
            "Возвращает классическую раскладку и исходные настройки мыши.",
        ),
        "reset.classic" => (
            "Classic PC",
            "Классический профиль",
        ),
        "reset.label" => (
            "Reset / Preset",
            "Сброс управления",
        ),
        "save_failed" => (
            "Applied live, but failed to save controls.ini ({0}).",
            "Применено, но controls.ini не сохранён ({0}).",
        ),
        "saved" => (
            "{0} → {1} ({2})",
            "{0}: {1}. Файл: {2}",
        ),
        "saved.profile.keep" => (
            "Controls profile → {0} ({1}): bindings kept.",
            "Профиль: {0}. Привязки сохранены. Файл: {1}",
        ),
        "saved.profile.replace" => (
            "Controls profile → {0} ({1}): all bindings replaced.",
            "Профиль: {0}. Привязки заменены. Файл: {1}",
        ),
        "saved.reset" => (
            "Reset all controls to Classic PC defaults ({0}).",
            "Классические настройки восстановлены ({0}).",
        ),
        "sensitivity.about" => (
            "Mouse look speed multiplier (works for both stick and direct camera; [ and ] adjust live).",
            "Скорость поворота камеры мышью в обоих режимах. Клавиши [ и ] меняют её на ходу.",
        ),
        "sensitivity.label" => (
            "Mouse sensitivity",
            "Чувствительность мыши",
        ),
        "wheel.about" => (
            "Reverse scroll wheel direction for weapon/radio cycling.",
            "Меняет направление прокрутки оружия и радиостанций.",
        ),
        "wheel.label" => (
            "Invert wheel scroll",
            "Инверсия колеса мыши",
        ),
        _ => return None,
    };
    Some(if larp_core::i18n::language() == "ru" { ru } else { en })
}

pub(super) fn text(key: &str) -> &'static str {
    lookup(key).expect("known control menu text key")
}

pub(super) fn format(key: &str, args: &[&dyn Display]) -> String {
    larp_core::i18n::format_template(text(key), args)
}

/// The English source text for bindings lives on each ControlMeta.
pub(super) fn binding(meta: crate::modules::gameinput::mouse::ControlMeta) -> (&'static str, &'static str) {
    if larp_core::i18n::language() == "ru"
        && let Some(localized) = russian_binding(meta.key)
    {
        return localized;
    }
    (meta.label, meta.about)
}

fn russian_binding(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "aim_key" => (
            "Прицел с клавиатуры (LT)",
            "Дублирует левый курок. Правая кнопка мыши по-прежнему прицеливается и тормозит.",
        ),
        "cover" => (
            "Укрытие / След. вкладка (RB)",
            "Укрытие пешком, смена вкладки при открытом колесе и стрельба из транспорта.",
        ),
        "crouch" => (
            "Спринт / Гудок (LS)",
            "В схеме игры это спринт пешком и гудок в транспорте.",
        ),
        "dpad_down" => (
            "Крестовина вниз",
            "Переключает персонажа или перемещает курсор вниз в меню.",
        ),
        "dpad_left" => (
            "Крестовина влево",
            "Действие по ситуации или перемещение влево в меню.",
        ),
        "dpad_right" => (
            "Крестовина вправо",
            "Взаимодействие или перемещение вправо в меню.",
        ),
        "dpad_up" => (
            "Крестовина вверх",
            "Открывает телефон или перемещает курсор вверх в меню.",
        ),
        "enter_vehicle" => (
            "Сесть / Угнать (Y)",
            "Кнопка Y. Сесть в транспорт, угнать его или выйти.",
        ),
        "flight_fire" => (
            "Полёт: огонь (RB)",
            "На месте пилота стреляет из бортового оружия. В классическом профиле это пробел или Num0.",
        ),
        "flight_gear" => (
            "Полёт: шасси (LS)",
            "На месте пилота выпускает или убирает шасси. В классическом профиле это G.",
        ),
        "flight_pitch_down" => (
            "Полёт: опустить нос",
            "На месте пилота наклоняет нос вниз. В классическом профиле это W или Num8.",
        ),
        "flight_pitch_up" => (
            "Полёт: поднять нос",
            "На месте пилота поднимает нос для взлёта или набора высоты. В классическом профиле это S или Num5.",
        ),
        "flight_roll_left" => (
            "Полёт: крен влево",
            "На месте пилота наклоняет влево. В классическом профиле это A или Num4.",
        ),
        "flight_roll_right" => (
            "Полёт: крен вправо",
            "На месте пилота наклоняет вправо. В классическом профиле это D или Num6.",
        ),
        "flight_throttle_down" => (
            "Полёт: тормоз / Снижение",
            "На месте пилота тормозит самолёт или опускает вертолёт (LT). В классическом профиле это Num−.",
        ),
        "flight_throttle_up" => (
            "Полёт: тяга / Набор высоты",
            "На месте пилота добавляет тягу или поднимает вертолёт (RT). В классическом профиле это Num+.",
        ),
        "flight_yaw_left" => (
            "Полёт: поворот влево (X)",
            "На месте пилота поворачивает влево. В классическом профиле это Q или Num7.",
        ),
        "flight_yaw_right" => (
            "Полёт: поворот вправо (B)",
            "На месте пилота поворачивает вправо. В классическом профиле это E или Num9.",
        ),
        "focus" => (
            "Фокус (LS + RS)",
            "Нажимает оба стика разом. Можно назначить Caps Lock, боковую кнопку мыши или другую клавишу.",
        ),
        "handbrake" => (
            "Ручник (A)",
            "Действует при езде с клавиатуры. В кинокамере уступает кнопке X для автовождения.",
        ),
        "headlights" => (
            "Фары за рулём",
            "При езде с клавиатуры переключает фары (B). Если удерживать, персонаж также пригнётся.",
        ),
        "horn" => (
            "Гудок за рулём",
            "При езде с клавиатуры удерживай для гудка (LS). За рулём заменяет действие той же клавиши пешком.",
        ),
        "interact" => (
            "Взаимодействие",
            "Выполняет подсказанное действие и нажимает крестовину вправо.",
        ),
        "jump" => (
            "Ближний бой (X)",
            "В схеме игры это удар в ближнем бою и действия по ситуации.",
        ),
        "left_stick_drag" => (
            "Головоломки: левый стик",
            "Удерживай клавишу и двигай мышь. При отпускании стик вернётся в центр. В классическом профиле это Mouse4.",
        ),
        "look_behind" => (
            "Взгляд назад (RS)",
            "Нажимает правый стик. То же делает средняя кнопка мыши, если она свободна.",
        ),
        "menu" => (
            "Пауза (Start)",
            "Открывает меню паузы.",
        ),
        "move_down" => (
            "Назад / Тормоз",
            "Идти назад пешком или тормозить и ехать задним ходом.",
        ),
        "move_left" => (
            "Влево / Руль влево",
            "Шагнуть влево пешком или повернуть руль влево.",
        ),
        "move_right" => (
            "Вправо / Руль вправо",
            "Шагнуть вправо пешком или повернуть руль вправо.",
        ),
        "move_up" => (
            "Вперёд / Газ",
            "Идти вперёд пешком или ускоряться за рулём.",
        ),
        "radio_wheel" => (
            "Радио / Меню машины",
            "При езде с клавиатуры нажимает крестовину влево. За рулём это меню машины или поворотники, пешком — радио.",
        ),
        "reload" => (
            "Присесть / Назад (B)",
            "В схеме игры это приседание пешком и возврат в меню.",
        ),
        "right_stick_drag" => (
            "Головоломки: правый стик",
            "Когда появится значок R, удерживай назначенную клавишу (обычно R или Mouse5) и двигай мышь. При отпускании стик вернётся в центр.",
        ),
        "right_stick_mouse" => (
            "Правый стик мышью",
            "Удерживай, чтобы двигать правый стик мышью, например в мини-играх. Нужен LARP_MOUSE_CAMERA=direct.",
        ),
        "shoot_key" => (
            "Стрельба с клавиатуры (RT)",
            "Дублирует правый курок. Левая кнопка мыши по-прежнему стреляет и даёт газ.",
        ),
        "sprint" => (
            "Прыжок / Подтвердить (A)",
            "В схеме игры это прыжок пешком, подтверждение в меню и ручник в машине.",
        ),
        "view" => (
            "Камера / Вид (Back)",
            "Переключает расстояние до камеры или режим вида.",
        ),
        "walk" => (
            "Медленная ходьба",
            "Удерживай для медленной ходьбы. Скорость задаёт LARP_WALK_SCALE (0,4 по умолчанию). Клавиша задаётся здесь или через LARP_WALK_KEY.",
        ),
        "weapon_wheel" => (
            "Колесо оружия (LB)",
            "Удерживай, чтобы открыть колесо оружия и предметов.",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn russian_bindings_fit_the_classic_controls_column() {
        for meta in crate::modules::gameinput::mouse::CONTROLS {
            let (label, about) = super::russian_binding(meta.key)
                .unwrap_or_else(|| panic!("missing translation for {}", meta.key));
            assert!(larp_core::i18n::display_width(label) < 32, "{label}");
            assert!(about.chars().any(|c| ('А'..='я').contains(&c)), "{about}");
        }
    }
}
