# Phase 0 Research: Современный минималистичный UI Диктора без внешних зависимостей

**Feature**: `007-modern-minimal-ui` | **Date**: 2026-12-08

## 1. Адаптация заголовка окна и фона на Windows 10/11 без изменения Cargo.toml

- **Decision**: Вызывать `DwmSetWindowAttribute` из системной `dwmapi.dll` динамически через `LoadLibraryW` + `GetProcAddress` (модуль `Win32_System_LibraryLoader` уже включён в `Cargo.toml`). Применять атрибуты:
  - `DWMWA_USE_IMMERSIVE_DARK_MODE` (`20`) — включает тёмный системный заголовок окна и инверсию системных кнопок;
  - `DWMWA_WINDOW_CORNER_PREFERENCE` (`33`, значение `DWMWCP_ROUND = 2`) — аккуратные скругления окна на Windows 11;
  - `DWMWA_CAPTION_COLOR` (`35`) — задаёт цвет заголовка окна (`COLORREF`), точно совпадающий с `ThemePalette.window_bg`, чтобы шапка бесшовно сливалась с клиентской областью;
  - `DWMWA_SYSTEMBACKDROP_TYPE` (`38`, значение `DWMSBT_MAINWINDOW = 2` = Mica) как опциональный атрибут (если поддерживается).
- **Rationale**: Не требует добавления новых крейтов и даже правки `Cargo.toml`/`Cargo.lock`. На Windows 10 или при отключённом композиторе неподдерживаемые атрибуты безопасно возвращают `HRESULT` ошибки и игнорируются, оставляя корректный цвет фона.
- **Alternatives considered**:
  - *Безрамочное окно через `WM_NCCALCSIZE`*: даёт полный контроль над заголовком, но ломает или усложняет Snap Layouts Windows 11, системные тени, перетаскивание и HiDPI resize. Отклонено как избыточный риск («без оверинжиниринга»).
  - *Добавление фичи `Win32_Graphics_Dwm` в `Cargo.toml`*: возможно, но динамический вызов `dwmapi.dll` сохраняет `Cargo.toml` и `Cargo.lock` абсолютно нетронутыми и гарантирует мягкий fallback на старых сборках Windows.

## 2. Определение системной темы на Windows и реакция на её смену

- **Decision**: Читать `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme` (`REG_DWORD`: `0` = Dark, `!= 0` = Light) через уже подключённый `Win32_System_Registry` (`RegGetValueW`), по умолчанию `Light` если ключ отсутствует. Подписаться на `WM_SETTINGCHANGE` (`lParam == "ImmersiveColorSet"`) в `wnd_proc` окон Настроек и Импорта, обновляя `ThemePalette`, `DwmSetWindowAttribute`, кисть `EDIT` и вызывая `InvalidateRect`.
- **Rationale**: Стандартный документированный механизм Windows 10/11, используемый без недокументированных API (не используется `uxtheme` ordinal 135/136).

## 3. Выбор поверхности отрисовки Direct2D для Настроек и Импорта на Windows

- **Decision**: Использовать `ID2D1DCRenderTarget` + двойную буферизацию через `CreateDIBSection` (или `ID2D1HwndRenderTarget` на `HWND` в `WM_PAINT`) совместно с `DirectWrite` (`Segoe UI` / `Segoe UI Variable` fallback на `Segoe UI`). Проверим: `ID2D1HwndRenderTarget` (`D2D1_HWND_RENDER_TARGET_PROPERTIES`) с `BeginDraw()`/`EndDraw()` на `WM_PAINT` и `Resize()` на `WM_SIZE`/`WM_DPICHANGED`:
  - Не выделяет `DIBSection` на каждый кадр;
  - Автоматически обрезает область рисования вокруг дочернего `HWND` (`WS_CLIPCHILDREN`), что важно для окна Импорта, где снизу живёт нативный `EDIT`!
  - Поддерживает `D2DERR_RECREATE_TARGET` (пересоздание при сбросе GPU/сессии RDP).
- **Rationale**: `WS_CLIPCHILDREN` + `ID2D1HwndRenderTarget` идеально дружит с единственным дочерним нативным элементом `EDIT` в `ImportWindow`, исключает мерцание и потребляет `0%` CPU в простое.
- **Alternatives considered**:
  - *`UpdateLayeredWindow` как в оверлее*: отключает стандартный заголовок окна и несовместимо с дочерним `EDIT` и `GetOpenFileNameW`. Отклонено.

## 4. Кастомный селектор микрофона и клавиатурная навигация на Windows

- **Decision**:
  - Вместо `COMBOBOX` рисовать в Direct2D капсулу-селектор с иконкой микрофона, усечённым названием (`DWRITE_TRIMMING_GRANULARITY_CHARACTER` + ellipsis trimming sign) и шевроном `▾`; по клику или `Space`/`Enter` открывать системное `CreatePopupMenu` + `TrackPopupMenu` ровно под капсулой (с галочкой `MF_CHECKED` на выбранном устройстве).
  - Клавиатурная навигация: вести индекс фокуса (`focus_idx: Option<usize>`) по интерактивным зонам окна; `Tab` / `Shift+Tab` перемещает фокус (в `ImportWindow` также циклически передавая фокус на дочерний `EDIT` и обратно через сабклассинг или `WM_KEYDOWN`), `Space`/`Enter` активирует элемент, `ArrowLeft`/`ArrowRight` переключают сегментные контролы. При наведении мыши (`WM_MOUSEMOVE` + `TrackMouseEvent(TME_LEAVE)`) подсвечивать активный элемент.
- **Rationale**: Полностью убирает последний устаревший Win32-контрол (`COMBOBOX`), при этом всплывающее меню нативно поддерживает длинные списки, прокрутку, скроллбар и доступность.

## 5. Плавность анимаций без холостой нагрузки на CPU (0% CPU в простое)

- **Decision**:
  - **Оверлей** ([windows/overlay.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/windows/overlay.rs), [macos/overlay.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/macos/overlay.rs)): использует уже существующий 33 мс тик в `AppCoordinator::on_ui_tick` (вызывается только пока `state == DictationState::Capturing`!). Вместо `bar_history.rotate_left(1)` + `% 3` jitter используем массив целевых/сглаженных значений с экспоненциальной интерполяцией (`lerp` + мягкая фазовая модуляция по синусу, чтобы центральные столбики дышали естественно даже на тихой речи). Когда оверлей скрыт, тик ничего не рисует.
  - **Окна Настроек и Импорта**: таймер анимации (33 мс `SetTimer` на Windows / `NSTimer` или `NSAnimationContext` на macOS) работает **только** пока активен тест микрофона ИЛИ идёт короткий переход тумблера (затухает за ~180 мс). В обычном состоянии покоя таймер остановлен (`0%` CPU).

## 6. Современный AppKit UI на macOS (`objc2-app-kit`)

- **Decision**:
  - Использовать нативные классы `objc2-app-kit` без добавления крейтов: `NSVisualEffectView` (материал `UnderWindowBackground` / `Sidebar`, `BlendingMode::BehindWindow`), `FullSizeContentView` + `setTitlebarAppearsTransparent(true)`, карточки на `NSView` с `wantsLayer = true` и `CALayer` (`cornerRadius = 12.0`, `borderWidth = 1.0`, `borderColor` и `backgroundColor` обновляются в `viewDidChangeEffectiveAppearance`), `NSSwitch` (современные тумблеры macOS 10.15+), `NSSegmentedControl` (режим и язык), кастомный `NSView` для кейкапов и плавного векторного VU-метра, а `DictorDropView` ([widgets.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/macos/widgets.rs)) дополняется отрисовкой пунктирной рамки и подсветкой при `draggingEntered` / `draggingExited`.
- **Rationale**: Полностью идиоматичный вид macOS Ventura/Sonoma/Sequoia в единой цветовой системе и логике карточек с Windows-версией, при этом `otool -L` по-прежнему содержит только системные фреймворки.
