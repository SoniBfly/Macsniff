# Macsniff

![Macsniff](design/banner.png)

**Check your MacBook before you buy.**

[Русский](#русский) | [English](#english)

## Русский

Когда я покупал MacBook с рук, хотелось одну программу, которая прямо на встрече с продавцом проверит всё сразу. Так появился Macsniff — один `Macsniff.app`, который запускается с флешки на Mac с Apple Silicon и macOS 13+. Что он умеет:
* считывает серийный номер, чтобы сверить его с корпусом, и кнопкой открывает Apple Check Coverage;
* проверяет Activation Lock и регистрацию в MDM / DEP, а Find My подтверждаете вы сами — если блокировка включена, пишет **WALK AWAY**;
* показывает модель, чип, память и SSD, циклы и здоровье аккумулятора, скорость и износ SSD, гоняет тест ячеек RAM;
* нагружает CPU и GPU от 30 с до 60 мин и рисует графики;
* проводит по проверке экрана (цветные заливки), клавиатуры, трекпада, портов, камеры, микрофона, динамиков, Wi-Fi и Bluetooth;
* ставит оценку из 100 и выносит вердикт, отчёт сохраняет в HTML, PDF или JSON сессии.

Работает без интернета — кроме страницы Check Coverage и необязательной установки `smartctl` через Homebrew.

---

### Сборка

Нужны Rust (1.85+), Node.js, npm и Xcode Command Line Tools:

```bash
./run.sh     # режим разработки
./build.sh   # проверки, тесты и релизная сборка
```

- Результат: `target/aarch64-apple-darwin/release/bundle/macos/Macsniff.app`
- Скопируйте `.app` на флешку с APFS или HFS+. На проверяемом Mac ничего ставить не нужно.

### Gatekeeper

Приложение не подписано и не нотаризовано. Правый клик по нему → **Открыть**, или:

```bash
xattr -dr com.apple.quarantine /path/to/Macsniff.app
```

Лицензия: **Apache License 2.0** — см. `LICENSE`.

## English

When I was buying a used MacBook, I wanted one app that checks everything right at the meeting with the seller. So Macsniff is a single `Macsniff.app` you can run from a flash drive on an Apple Silicon Mac with macOS 13+. Here's what it does:
* reads the serial number and lets you compare it with the case, with a button that opens Apple Check Coverage;
* checks Activation Lock, MDM / DEP enrollment, and you confirm Find My yourself — if a lock is on, it says **WALK AWAY**;
* shows the model, chip, memory and SSD, battery cycles and health, SSD speed and wear, and runs a RAM pattern test;
* puts CPU and GPU under load for 30 s to 60 min and charts the results;
* walks you through the display (color fills), keyboard, trackpad, ports, camera, microphone, speakers, Wi-Fi and Bluetooth;
* gives a score out of 100 and a verdict, and saves a report as HTML, PDF or session JSON.

It works offline, except for the Check Coverage page and the optional `smartctl` install through Homebrew.

---

### Build

You need Rust (1.85+), Node.js, npm and the Xcode Command Line Tools:

```bash
./run.sh     # dev mode
./build.sh   # checks, tests and release build
```

- Result: `target/aarch64-apple-darwin/release/bundle/macos/Macsniff.app`
- Copy the `.app` to an APFS or HFS+ flash drive. The Mac you're checking needs nothing installed.

### Gatekeeper

The app isn't signed or notarized. Right-click it → **Open**, or:

```bash
xattr -dr com.apple.quarantine /path/to/Macsniff.app
```

License: **Apache License 2.0** — see `LICENSE`.
