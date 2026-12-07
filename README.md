# NoxCord

**NoxCord** — нативный десктопный клиент Discord, переписанный с нуля на языке **Rust**.

Разработан для избавления от накладных расходов Electron/Chromium: быстрый запуск, низкое потребление ОЗУ, чистая модульная архитектура и встроенная поддержка HTTP/SOCKS5 прокси.

## Архитектура (Cargo Workspace)

- `crates/noxcord-model` — модели данных Discord API v10 (`Snowflake`, `User`, `Guild`, `Channel`, `Message`, `GatewayPayload`, `SecretToken`).
- `crates/noxcord-storage` — конфигурация TOML (`AppConfig`), безопасное хранение токена (`keyring`), дисковый LRU-кэш медиа.
- `crates/noxcord-rest` — асинхронный HTTP-клиент (`reqwest` + `rustls`), bucket rate-limiter, поддержка HTTP/SOCKS5 прокси.
- `crates/noxcord-gateway` — WebSocket Gateway v10 клиент с FSM, heartbeat jitter, потоковой распаковкой `zlib-stream` и автоматическим `RESUME`.
- `crates/noxcord-voice` — интерфейс `VoiceEngine` и базовая заглушка `NoopVoiceEngine` (задел на v0.3).
- `crates/noxcord-core` — фоновый актор `NoxCore`, `AppState`, оптимистичная отправка сообщений, `MediaManager` и встроенный демо-режим.
- `crates/noxcord-ui` — нативный GUI на `iced` (v0.13, `wgpu` + `tiny-skia` fallback) с темами `NoxDark`, `Midnight`, `Light`.
- `crates/noxcord-app` — бинарный крейт `noxcord`.

## Сборка и запуск

Требуется Rust `1.82+` (Edition 2021).

```bash
# Сборка всего workspace
cargo build --workspace

# Запуск тестов
cargo test --workspace

# Проверка линтером и форматированием
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# Запуск приложения
cargo run -p noxcord-app
```

На Linux для сборки `iced` могут понадобиться системные пакеты:
```bash
sudo apt-get install -y pkg-config libx11-dev libxkbcommon-dev libwayland-dev libdbus-1-dev
```

## Предупреждение (Discord ToS)

Использование сторонних клиентов с пользовательским токеном может нарушать Условия использования Discord (ToS). Используйте на свой страх и риск. Для безопасного тестирования интерфейса без токена доступен встроенный **Демо-режим** прямо на экране входа.
