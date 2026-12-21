# Проверка

Windows: `cargo test --locked`, `cargo clippy --locked --all-targets`, `cargo build --release --locked`, `dumpbin /dependents target\release\dictor.exe`. В отдельной тестовой сессии с синтетическими данными повторить US1–US3 из spec.md с RU/EN в Блокноте и Electron, отдельно проверить смену копии во время задержки и содержимое журнала. Не заменять рабочий exe и не тестировать ввод в пользовательских окнах.
