# Этап 0 — решения для компактного порта

[Спецификация](spec.md) · 15.12.2026. Исследованы исходники и документация. Замеры на телефоне ещё предстоят.

## R1. Повторное использование

| Источник | Решение и причина | Отвергнутая альтернатива |
|---|---|---|
| [tinyasr](../../vendor/tinyasr/Cargo.toml) | Path-зависимость с обычным std. Прямые Rust-вызовы Models, Session, Event | C API и JSON-события движка добавляют преобразования |
| [assets](../../src/asr/assets.rs), [engine](../../src/asr/engine.rs) | Подключить исходные модули с сохранением crate::asr::assets. AsrEngine::load_embedded распаковывает модели и задаёт потоки | Повторное размещение моделей в APK assets и распаковка на диск |
| [resample](../../src/audio/resample.rs), [formatting](../../src/asr/formatting.rs) | Подключить непосредственно с тестами. Resampler16k::push и finish, append_words и compose_with_prefix | Второй ресемплер и форматирование в Java |
| [worker](../../src/asr/worker.rs) | Сохранить семантику apply_events. Commit добавляет слова и сбрасывает open/tail, Partial заменяет конец, Eou не заканчивает диктовку | Поток через WAV и current_text, обрезающий подтверждённую часть до 360 символов, непригодны для полной копии |
| [history](../../src/storage/history.rs), [draft](../../src/storage/draft.rs) | Мобильный формат с идентификатором сеанса | push_phrase удаляет равный текст, load_from маскирует ошибку, recover сам добавляет фразу |
| [recordings](../../src/storage/recordings.rs) | Отдельный необязательный PCM16 для резервного звука | Непрерывный WAV, текстовые спутники и импорт файлов выходят за границы задачи |

Корневой пакет — бинарное приложение с cpal, symphonia и panic=abort. Отдельный Cargo workspace под android/rust изолирует граф зависимостей. На Windows для тестов engine.rs добавить только под cfg(windows) зависимость windows с Win32_System_Threading из корневого манифеста. Не менять vendor и поведение настольного приложения.

## R2. Системная часть

Java 17 и системные Views. Одна панель для окна и Activity. Kotlin короче в части обработчиков, но добавляет стандартную библиотеку. Рисование из Rust потребует JNI-вызовов и ручной доступности. Обойтись без AndroidX, Compose и WebView. Для JNI выбрать jni 0.21 без invocation только под Android. Редкие события через serde_json и системный org.json. Аудио отдельно без JSON. [Контракт](contracts/bridge.md).

## R3. Запуск и остановка

Право запустить foreground service из фона и право микрофона while-in-use проверяются раздельно. Видимое окно на Android 15+ имеет значение для первого, но не гарантирует второе. Не держать микрофон или фиктивную службу записи заранее. Если прямой старт недоступен, использовать видимую Activity с отдельным нажатием. [Правила запуска](https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start).

Для длительной кнопки испытать пользовательскую службу specialUse с описанием назначения и выключением по действию пользователя. У записи отдельное время жизни и тип microphone. Применимость specialUse проверить, публикация не предполагается. [Типы служб](https://developer.android.com/develop/background-work/services/fgs/service-types). На API 31+ запросить [немедленное уведомление](https://developer.android.com/reference/android/app/Notification.Builder#setForegroundServiceBehavior(int)). [Отказ в уведомлениях](https://developer.android.com/develop/ui/views/notifications/notification-permission) может оставить только диспетчер задач. При сомнении в доступности остановки использовать экран.

## R4. Сборка

[AGP 9.2.0](https://developer.android.com/build/releases/agp-9-2-0-release-notes), Gradle 9.4.1, JDK 17, [SDK 37](https://developer.android.com/about/versions/17/setup-sdk), NDK 28.2.13676358. Один APK на ABI. Модели занимают 35 337 796 байт в gzip, около 33,70 МиБ. До 40 МиБ остаётся 6,30 МиБ на остальное. Начать с opt-level=3, thin LTO, codegen-units=1, strip=symbols, panic=unwind. Сравнить размер и задержку до оптимизации размера. Проверить и ELF, и ZIP для [страниц 16 КиБ](https://developer.android.com/guide/practices/page-sizes).

[ARMv7](../../vendor/tinyasr/src/kernels.rs) использует NEON напрямую. Включить +neon только для armv7-linux-androideabi. Выполнить реальный декод на 32-битной системе, не обещать работу на CPU без NEON. [Поддержка NEON](https://developer.android.com/ndk/guides/cpu-arm-neon). На ARM64 не форсировать dotprod или i8mm. При проблемах Gradle с кириллицей в Windows использовать временный ASCII-путь через subst без копирования дерева.

## R5. Память

Атомарный индекс и отдельные файлы позволяют изолировать повреждённую фразу без SQLite, ORM и транзакций через JNI. PCM16 mono 16 кГц за 15 минут занимает 28 800 000 байт. На 11 записей приходится 302,13 МиБ, запас до 320 МиБ около 17,87 МиБ. Звук не копировать при завершении. При превышении PSS измерить вклад распаковки и очередей. В простое выгружать движок при необходимости. Постоянный процесс для прогрева не добавлять.
