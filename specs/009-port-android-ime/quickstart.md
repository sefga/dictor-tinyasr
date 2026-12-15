# Проверка будущей реализации

Это сценарий для этапа реализации. Сейчас в репозитории ещё нет Android-крейта, Gradle Wrapper и APK. Команды ниже выполняются из корня проекта в PowerShell после их появления. Нужны JDK 17, Rust 1.97.1, SDK command-line tools, переменная ANDROID_HOME, доступные sdkmanager и adb, тестовый телефон с разрешённой отладкой. На рабочем телефоне не стирать данные.

## 1. Инструменты и сборка

```powershell
sdkmanager "platform-tools" "platforms;android-37" "build-tools;36.0.0" "ndk;28.2.13676358"
$env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358'
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk --locked
cargo test --manifest-path android/rust/Cargo.toml --locked
cargo clippy --manifest-path android/rust/Cargo.toml --locked --all-targets
cargo tree --manifest-path android/rust/Cargo.toml --target aarch64-linux-android -e normal
cargo test --locked
cargo check --locked
cargo build --release --locked
& .\android\gradlew.bat -p android :app:assembleDebug
```

Для первой генерации зафиксировать отдельный Cargo.lock до проверок --locked. Gradle вызывает cargo ndk из android/rust для каждого ABI и профиля перед упаковкой. Независимая проверка линковки из этого каталога:

```powershell
cargo ndk -p 26 -t arm64-v8a -t armeabi-v7a -o ../app/build/verification/jniLibs build --release --locked
```

В дереве Android не должно быть cpal, symphonia, Windows UI или второго движка. Проверить отсутствие дублированных моделей. Для релиза использовать локальную подпись из закрытой конфигурации вне репозитория, одинаковую для обновлений.

```powershell
& .\android\gradlew.bat -p android :app:assembleRelease
$bt = Join-Path $env:ANDROID_HOME 'build-tools/36.0.0'
$apks = @(Get-ChildItem .\android\app\build\outputs\apk\release -Filter '*.apk')
if ($apks.Count -ne 2) { throw 'Ожидаются два подписанных APK' }
foreach ($a in $apks) {
  if ($a.Length -gt 40MB) { throw $a.Name }
  & "$bt\apksigner.bat" verify --verbose $a.FullName
  if ($LASTEXITCODE) { throw 'Подпись' }
  & "$bt\zipalign.exe" -c -P 16 -v 4 $a.FullName
  if ($LASTEXITCODE) { throw 'Выравнивание' }
  & "$bt\aapt.exe" dump permissions $a.FullName
  jar tf $a.FullName | Select-String 'lib/|assets/'
}
```

Проверить сегменты LOAD arm64 через llvm-readelf -lW на фактической библиотеке из пакета, Align ≥ 0x4000. Проверить NEEDED через llvm-readelf -d, только системные библиотеки. Для страниц 16 КиБ дополнительно выполнить запуск на соответствующей системе. Проверить размер каждой части пакета и строки рабочего кода после форматирования по C-03.

## 2. Установка

```powershell
adb devices
adb shell getprop ro.build.version.sdk
adb shell getprop ro.product.cpu.abilist
adb shell getconf PAGE_SIZE
$abi = (adb shell getprop ro.product.cpu.abi).Trim()
$apk = @($apks | Where-Object { $_.Name.Contains($abi) })
if ($apk.Count -ne 1) { throw 'Проверить ABI и имена APK' }
adb install -r $apk[0].FullName
adb shell am start -n app.dictor.local/.MainActivity
adb shell dumpsys meminfo app.dictor.local
```

При нескольких устройствах выбрать ANDROID_SERIAL. Для обновления сначала установить предыдущий пакет с тем же ключом, создать историю, черновик и звук, затем повторить install -r с новым пакетом. Не подменять проверку чистой установкой.

## 3. Испытания Android

В android/app/build.gradle.kts задать testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner". Зафиксировать совместимые версии androidx.test:runner и junit:junit через androidTestImplementation. Использовать [AndroidJUnitRunner](https://developer.android.com/training/testing/instrumented-tests/androidx-test-libraries/runner) только в тестовом APK. На выделенном устройстве с отладкой выполнить из корня проекта после появления тестов:

```powershell
& .\android\gradlew.bat -p android :app:connectedDebugAndroidTest
if ($LASTEXITCODE) { throw 'Ошибка инструментальных тестов' }
& .\android\gradlew.bat -p android :app:dependencies --configuration releaseRuntimeClasspath
```

Проверить XML под android/app/build/outputs/androidTest-results/connected/ на наличие выполненных FirstUseTest и PrivacyTest без пропусков и ошибок. Пустой набор не засчитывается. Убедиться, что JUnit и AndroidX Test отсутствуют в releaseRuntimeClasspath. Действия с системными разрешениями и звонком, которые не покрывает runner, повторить вручную.

## 4. Приёмка

1. **Первый прототип.** Сначала без открытия микрофона имитировать потерю права, канала и доступной команды остановки. До запуска указать в verification/prototype.md модель, ABI, сборку, ОС, права, режим и причину допустимости старта. Отдельно вести 20 попыток на режим с исходом, фактическим источником сигнала старта, доступностью остановки и задержкой освобождения микрофона. Переход на экран не засчитывать как прямой успех. При неопределённом результате оставить только экранный режим. Записать конфигурацию до испытания и фактическую причину отказа. На современном ARM64 при допустимых условиях проверить прямой путь с реальным захватом и запасной остановкой. На ARMv7 и бюджетном ARM64 повторить запуск и декод. Затем запретить уведомления, заблокировать канал, открыть защищённое окно и проверить явный резерв по [контракту](contracts/bridge.md). Без доступной остановки микрофон не включается. При отсутствии прямого пути на всех современных ARM64 остановить расширение прототипа и пересмотреть способ запуска.
2. **SC-01–07, SC-11–12.** Авиарежим, свежая установка, проба, все комбинации прав. Повторить с двумя клавиатурами и без них. Измерять непосредственно до вставки. Проверить 40 эталонных записей через тестовый вход PCM без файлового импорта в релизе. Корпус и разрешение на его использование подготовить до замеров. Применять одинаковые блоки, язык и параметры на ПК и телефоне.
3. **SC-08–10, SC-15–16.** Проверить каждую строку E01–E13. После первой контрольной копии на тестовом устройстве выполнить adb shell am force-stop app.dictor.local и вручную открыть приложение. Сравнить с отменой и приватной пробой. В тестах Rust имитировать отказы до и после каждой публикации, отсутствие места и порчу одной записи. Для отказов не заполнять диск рабочего телефона.
4. **SC-13–14.** Три полные пары по 8 часов, замеры PSS после 5 минут и в пике, проверка после поворота, TalkBack и текста 200%. Отдельно записать выгрузки и случаи недоступности микрофона.

Пороговые значения и повторы задаёт [таблица приёмки](spec.md). В протоколе указывать версию сборки, ABI, ОС, устройство, права, прямой или экранный путь, число успехов, время, память, ошибки и пропуски. Без реального измерения ставить «не проверено». Не включать пользовательский текст и аудио в отчёт.
