# Implementation Plan: Полное визуальное единство и подтверждённая сборка UI для macOS

**Branch**: `008-macos-ui-parity` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/008-macos-ui-parity/spec.md`

## Summary

Доводим интерфейс macOS (`src/ui/macos/widgets.rs`, `settings.rs`, `import.rs`) до полного визуального и поведенческого единства с Windows-версией на базе общих токенов [src/ui/theme.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/theme.rs): заменяем стандартные системные кнопки и `NSPopUpButton` на кастомные векторные виджеты (`DictorButtonView`, `DictorSelectorView`, `DictorBadgeView`, `DictorTextBoxBgView`) с hover-откликом, микро-иконками, мгновенной перерисовкой при смене темы (`viewDidChangeEffectiveAppearance`) и выводом открываемых окон на передний план, затем проверяем сборку, `clippy -D warnings`, тесты и упаковку `Dictor.app` на реальном раннере `macos-15` в GitHub Actions.

## Technical Context

**Language/Version**: Rust (`edition = 2024`)
**Primary Dependencies**: Существующие macOS-зависимости из [Cargo.toml](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/Cargo.toml) (`objc2 = "0.6"`, `objc2-app-kit = "0.3"`, `objc2-core-foundation = "0.3"`, `objc2-foundation = "0.3"`), без добавления новых крейтов.
**Storage**: Без изменений.
**Testing**: Windows `cargo test --release --locked --offline` + GitHub Actions `macos-15` (`cargo check`, `cargo clippy -- -D warnings`, `cargo test --release`, `build-macos-app.sh`, `lipo`, `otool -L`).
**Target Platform**: macOS Apple Silicon (`aarch64-apple-darwin`, `Dictor.app`) при сохранении Windows.
**Project Type**: Native desktop UI (`src/ui/macos/`).
**Performance Goals**: Событийная отрисовка AppKit (`0%` фонового CPU в покое).
**Constraints**: Ноль новых зависимостей; полное сохранение контрактов `AppCoordinator`; сохранение существующих пользовательских правок документации Gatekeeper (`README.md`, `release.yml`, `build-macos-app.sh`, `assets/macos/README-MACOS.txt`) нетронутыми.

## Constitution Check

- **I. Автономный нативный бандл/бинарник без внешних зависимостей**: **PASS** — только `AppKit`/`CoreGraphics`, 0 новых крейтов, `otool -L` проверяется в CI.
- **II. 100% локальная приватность и точность исходного вывода**: **PASS** — ASR и сетевой слой не затрагиваются.
- **III. Неинтрузивный UX уровня Wispr Flow**: **PASS** — оверлей не перехватывает фокус; окна открываются на передний план по запросу пользователя.
- **IV. Переносимость и чистота рабочей папки**: **PASS** — только системные пути профиля.
- **V. Строгая дисциплина границ и фактологическая верификация**: **PASS** — изменения ограничены `src/ui/macos/`, обязательная проверка на реальном `macos-15` раннере.

## Project Structure

### Documentation (this feature)

```text
specs/008-macos-ui-parity/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── macos-ui-contract.md
└── checklists/
    ├── requirements.md
    └── ux.md
```

### Source Code (repository root)

```text
src/ui/macos/
├── widgets.rs    # DictorButtonView, DictorSelectorView, DictorBadgeView, DictorTextBoxBgView, hover tracking, viewDidChangeEffectiveAppearance
├── settings.rs   # Замена NSButton/NSPopUpButton на кастомные виджеты, NSMenu микрофонов, логотип-волна, разрыв цикла ссылок в Drop
└── import.rs     # Замена NSButton на DictorButtonView, DictorTextBoxBgView вокруг NSTextView, иконки и фокус окна
```

**Structure Decision**: Все изменения изолированы внутри `src/ui/macos/` и опираются на уже созданные токены `src/ui/theme.rs`.

## Design Decisions & Traceability

1. **FR-001, FR-003** → `DictorButtonView` (`MacButtonStyle`, `MacIconKind`, `NSTrackingArea`) + `DictorBadgeView` → `src/ui/macos/widgets.rs`, `settings.rs`, `import.rs` → verify: `macos-15` CI compile/clippy + код-аудит.
2. **FR-002** → `DictorSelectorView` + `NSMenu::popUpContextMenu_withEvent_forView` + `onSelectMic:` → `src/ui/macos/widgets.rs`, `settings.rs` → verify: `macos-15` CI compile/clippy.
3. **FR-004** → `DictorTextBoxBgView` + `DictorDropZoneView` + `DictorDropView::new_with_hover` → `src/ui/macos/widgets.rs`, `import.rs` → verify: `macos-15` CI compile/clippy.
4. **FR-005, FR-006** → `viewDidChangeEffectiveAppearance` + `orderFrontRegardless` + `activate()` → `src/ui/macos/widgets.rs`, `settings.rs`, `import.rs` → verify: `macos-15` CI.
5. **FR-007, FR-008** → `Cargo.toml`/`Cargo.lock` неизменны, `gh run watch` на `macos-15` → verify: `ci.yml` зелёный на `windows` и `macos`.
