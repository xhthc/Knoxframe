<p align="center">
  <img src="docs/assets/knoxframe.png" width="126" alt="Радиовышка над домиком со светом в окне">
</p>

<h1 align="center">Knoxframe</h1>

<p align="center">
  <strong>Выделенный сервер на Rust для Project Zomboid Build 42</strong>
</p>

<p align="center">
  <a href="SECURITY.md"><img alt="Прототип для локальных тестов" src="https://img.shields.io/badge/status-local_prototype-A34B23?style=flat-square&amp;labelColor=29332B"></a>
  <a href="docs/PLAYTEST.md"><img alt="Проверенный клиент: 42.22.2" src="https://img.shields.io/badge/client-42.22.2-586732?style=flat-square&amp;labelColor=29332B"></a>
  <a href="Cargo.toml"><img alt="Rust edition 2024" src="https://img.shields.io/badge/Rust-2024-7E5132?style=flat-square&amp;labelColor=29332B"></a>
  <a href="#лицензия"><img alt="MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT_or_Apache--2.0-416253?style=flat-square&amp;labelColor=29332B"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="#сборка-и-тесты">Сборка</a> · <a href="docs/PLAYTEST.md">Плейтест</a> · <a href="docs/PROTOCOL.md">Протокол</a> · <a href="CONTRIBUTING.md">Как помочь</a> · <a href="https://github.com/xhthc/Knoxframe/issues">Ошибки</a>
</p>

Во время [теста на Windows](docs/PLAYTEST.md#native-createplayer-playtest) один игрок зашёл с чистого клиента 42.22.2, создал персонажа и прошёлся по небольшому участку Малдро. Игровую сессию ведёт Rust-сервер. Официальный Java-сервер нужен для подготовки тестовых данных. Перед подключением к Knoxframe его можно выключить.

> [!WARNING]
> **Только для локальных тестов.** Knoxframe не проверяет пароли и не сохраняет прогресс. Используйте отдельный профиль и адрес `127.0.0.1`.

## Что работает сейчас

| В игре | Чего ожидать |
| :--- | :--- |
| Вход в мир | Один игрок, без модов, с параметром `-nosteam`. Версию 42.23 ещё не проверяли. |
| Прогулка по Малдро | Knoxframe отправляет записанные чанки и может дочитать недостающие из локального сохранения. Где заканчиваются данные, там обрывается карта. |
| Создание персонажа | Инвентарь пуст, даже если в редакторе выбрать одежду. При повторном входе персонаж не восстановится. |
| Двери и предметы | Клик по двери может отменить действие. Подбор предмета иногда зацикливается. Сервер не синхронизирует состояние дверей. |
| Время суток | Часы идут, но освещение остаётся утренним. |

Зомби, транспорт, крафт, авторизация через Steam и моды пока не поддерживаются.

### Следующий плейтест

Два игрока заходят в один мир. Первый открывает дверь и кладёт банку консервов в шкаф. Второй видит открытую дверь, заходит и забирает банку. После перезапуска сервера оба возвращаются теми же персонажами. Дверь открыта, шкаф пуст, у второго игрока ровно одна банка.

## Сборка и тесты

Понадобится стабильная версия Rust. Обычные тесты можно запустить без установленной игры.

```sh
git clone https://github.com/xhthc/Knoxframe.git
cd Knoxframe
cargo build --locked -p pz-server
cargo test --workspace --locked
```

<details>
<summary>Windows: компоновщик GNU не находит <code>gcc_eh</code> или <code>gcc</code></summary>

Если у вас установлен GNULLVM, для сборки, тестов и запуска замените `cargo` на `cargo +stable-x86_64-pc-windows-gnullvm`.

</details>

### Вход на локальный сервер

Сначала [подготовьте стартовые данные](docs/PLAYTEST.md#regenerate-the-native-bootstrap). Понадобятся своя копия игры 42.22.2 и Python 3. В репозитории нет игровых файлов и готового мира.

Откройте PowerShell в корне проекта. Выберите свободный порт и точку появления внутри записанного участка. В примере указаны координаты из теста в Малдро:

```powershell
cargo run --locked -p pz-server -- `
  --bind 127.0.0.1:16374 --max-players 1 `
  --bootstrap-dir local/test-bootstrap `
  --spawn-point 10819,9433,0
```

Запустите чистый клиент с `-nosteam`, отдельным `-cachedir` и без модов. Подключитесь к `127.0.0.1:16374` и пройдите несколько клеток. В журнале сервера после `PlayerConnect` ищите строки `PlayerUpdate` с меняющимися координатами.

## Устройство проекта

| Модуль | Назначение |
| :--- | :--- |
| [pz-server](crates/pz-server) | Сессии, создание персонажа, отправка карты и игровые часы |
| [pz-raknet](crates/pz-raknet) | Транспорт UDP, упаковка и фрагментация сообщений |
| [pz-protocol](crates/pz-protocol) | Идентификаторы, кодирование и разбор пакетов |
| [pz-formats](crates/pz-formats) | Форматы файлов карты и данные тайлов |
| [pz-proxy](crates/pz-proxy) | Сравнение с оригинальным сервером при локальной разработке |

[Как сообщить об ошибке и предложить правку](CONTRIBUTING.md) · [Безопасность](SECURITY.md) · [Правила общения](CODE_OF_CONDUCT.md)

## Лицензия

Код Knoxframe доступен на выбор по [MIT](LICENSE-MIT) или [Apache-2.0](LICENSE-APACHE). Лицензии не распространяются на Project Zomboid и игровые ресурсы. Knoxframe не связан с The Indie Stone.

---

<p align="center">
  <a href="https://github.com/topics/project-zomboid">#project-zomboid</a> · <a href="https://github.com/topics/project-zomboid-build-42">#project-zomboid-build-42</a> · <a href="https://github.com/topics/rust">#rust</a> · <a href="https://github.com/topics/dedicated-server">#dedicated-server</a> · <a href="https://github.com/topics/game-server">#game-server</a> · <a href="https://github.com/topics/raknet">#raknet</a>
</p>
