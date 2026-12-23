<p align="center">
  <img src="icon.svg" alt="Leonida Law" width="84" />
</p>

<h1 align="center">Leonida Law</h1>

<p align="center">
  Realistic policing, non-lethal self-defense, witness &amp; stealth awareness, crime-scene search dispatch, and rurality-scaled response times for <strong>GTA VI (1.0.2.1)</strong> on Linux via <strong>PengVIn</strong>.
</p>

---

## Why Leonida Law?

In vanilla GTA VI, two things can break immersion fast:
1. **One-sided policing:** An NPC loses their mind after a minor fender bender and pulls a gun on you — you defend yourself and *you're* the one catching wanted stars while nearby patrol officers ignore them.
2. **Psychic, instant dispatch:** Do something minor in the middle of nowhere with nobody around, and police materialize on your GPS position within seconds.

**Leonida Law** is a native Linux **PengVIn** mod (ABI v1, written in Rust) that fixes both in one cohesive, live-configurable package — without touching Fire Department or Ambulance dispatch.

---

## Features

### Non-Lethal Self-Defense & NPC Policing
- **Non-lethal self-defense immunity:** When an unprovoked civilian pulls a weapon, aims at you, or attacks you, incapacitating them with **non-lethal force** (e.g., shooting them in the knee/leg or knocking them down) won't earn you a wanted level.
- **Lethal force still counts:** Headshots, fatal force, or executing an incapacitated NPC immediately voids self-defense and restores wanted consequences when witnessed.
- **Provocation matters:** Aiming at an NPC, trying to carjack them, swinging first, or firing unprovoked immediately marks *you* as the aggressor.
- **Patrol cops arrest hostile NPCs:** Nearby officers notice unprovoked armed/hostile NPCs and street shooters, dynamically register them with the Law subsystem, and move in to arrest them.

### Witness, Stealth & Alarm Realism
- **Zero witnesses, zero dispatch:** Crimes committed with **no living civilian witnesses and no police nearby** won't magically summon law enforcement.
- **Dead men tell no tales:** Dead or dying witnesses — including a sole witness killed cleanly in Focus Mode — cannot report crimes from the afterlife.
- **Stealth & gang-hideout awareness:** Hostile gang/enemy factions are excluded from 911 civilian witness counts and civilian self-defense tracking. Quiet, melee, and **suppressed-weapon** actions require line-of-sight beyond close earshot (`12 m`), while unsilenced gunfire uses the full audible witness range.
- **Electronic alarms & CCTV:** Triggered bank/store security alarms and CCTV sightings always bypass the human-witness check and report to dispatch normally.

### Realistic Police Response Times & Crime-Scene Dispatch
- **Per-crime delays & presets:** Independent base delays for **Petty Crime**, **Common Stores**, **Jewelry / Pawn**, **Grand Theft Auto**, **Gang Spots**, and **Higher-End Heists**, plus built-in presets (*Realistic*, *Slow*, *Fast*, *Instant*, *Vanilla*).
- **Leonida rurality & wilderness scaling:** Automatically scales dispatch time by distance to the nearest Leonida precinct/sheriff station, off-road distance from paved road nodes, and local pedestrian density — downtown Vice City stays responsive (`~1.0x`), while remote counties and wilderness take realistically longer (up to `3.5x`).
- **Crime-scene search dispatch:** If you flee unseen before the dispatch timer expires, responding units are routed to the **original crime scene** in Searching mode instead of homing onto your live GPS position (unless you commit another witnessed crime or a patrol spots you).
- **Dynamic escalation & nearby cops:** Escalating a crime mid-countdown tightens the timer automatically, and an officer already within immediate range breaks the hold immediately.

### Toggleable GPU HUD Widget
Displays area tier, rurality multiplier, nearby witness & cop status, active dispatch countdown progress bar, crime-scene distance, and brief status notices. Toggle anytime with **`Ctrl+F8`** (rebindable) or move it to any screen corner in the settings menu.

---

## Screenshots

### Dispatch HUD States

| Idle / Area & Witness Status | Active Dispatch Hold | Police Dispatched |
| :---: | :---: | :---: |
| ![Idle HUD](images/01-hud-idle.png) | ![Dispatch Countdown HUD](images/02-hud-dispatch-countdown.png) | ![Police Dispatched HUD](images/03-hud-dispatched.png) |

> **Tip:** If you prefer the HUD widget not to overlap the game's top-right wanted stars, switch **HUD Corner** to *Top Left*, *Bottom Right*, or *Bottom Left* live in the settings menu.

### Live In-Game Settings (`Pause → Settings → PengVIn → Mods`)

![Self-Defense and Witness Settings](images/04-settings-self-defense-witnesses.jpg)

![Per-Crime Delays and HUD Settings](images/05-settings-delays-hud.jpg)

---

## Installation (Prebuilt Release)

1. Download the latest `leonida-law-v0.1.3-linux-x86_64.tar.gz` archive from the [Releases](../../releases) page.
2. Extract the `leonida-law/` folder into your PengVIn mods directory (for example `~/.local/share/PengVIn/mods/leonida-law/`):
   ```bash
   tar -xzf leonida-law-v0.1.3-linux-x86_64.tar.gz -C ~/.local/share/PengVIn/mods
   ```
3. Open **PengVIn Launcher → Mods**, toggle **Leonida Law** on, and launch GTA VI.

---

## Configuration

Every setting is editable live inside **Pause → Settings → PengVIn → Mods → Leonida Law** and persisted automatically by PengVIn.

| Setting | Default | Description |
| :--- | :---: | :--- |
| **Toggle Dispatch HUD** *(Hotkey)* | `Ctrl+F8` | Shows or hides the HUD widget (rebindable for keyboard & gamepad). |
| **Self-Defense (Non-Lethal)** | `On` | Excuses non-lethal incapacitation against unprovoked aggressors. |
| **Cops Arrest Hostile NPCs** | `On` | Nearby patrol officers step in to arrest hostile/armed NPCs. |
| **Cop Reaction Range (m)** | `70` | Distance within which patrol cops react to hostile NPCs. |
| **Require Witnesses** | `On` | Suppresses unwitnessed crimes when zero civilians & zero cops are nearby (electronic alarms & CCTV still report). |
| **Quiet Witness Range (m)** | `50` | Max distance for civilians with line-of-sight to witness quiet/suppressed crimes. |
| **Gunfire Witness Range (m)** | `95` | Max distance for civilians to hear unsilenced gunfire. |
| **Realistic Response Delays** | `On` | Holds dispatch for the category + rurality countdown instead of instant response. |
| **Dispatch to Crime Scene** | `On` | Sends delayed units to the original crime scene in search mode if you fled unseen. |
| **Response Time Preset** | `Realistic` | Applies base delays across all 6 categories (*Realistic*, *Slow*, *Fast*, *Instant*, *Vanilla*). |
| **Rural / Wilderness Scaling** | `1.0` | Scales rurality delay multiplier (`0.0` = flat delays, `1.0` = realistic, up to `3.0`). |
| **Break Hold If Cop Nearby (m)** | `28` | Releases dispatch immediately if a real officer is already within range (`0` = disabled). |
| **Per-Crime Base Delays (s)** | `60 / 45 / 30 / 50 / 75 / 25` | Independent delays for *Petty*, *Store*, *Jewelry/Pawn*, *GTA*, *Gang Spot*, and *Major Heist* (`0` = instant). |
| **Show Dispatch HUD Widget** | `On` | Toggles the GPU-composited HUD card. |
| **HUD Corner** | `Top Right` | Screen corner (*Top Right*, *Top Left*, *Bottom Right*, *Bottom Left*). |
| **Verbose Debug Log** | `Off` | Writes detailed crime/witness/rurality/arrest diagnostics to `leonida-law.log`. |

---

## Building from Source

### Prerequisites
- Linux x86-64 with Rust toolchain **`1.100.1`** (pinned automatically by [rust-toolchain.toml](rust-toolchain.toml))
- A local **PengVIn** checkout containing `crates/pengvin-mod`

### Steps

1. Clone **LeonidaLaw** next to your local `PengVIn` checkout (or edit the `pengvin-mod` path in [Cargo.toml](Cargo.toml)):
   ```text
   parent-dir/
   ├── PengVIn/
   └── LeonidaLaw/
   ```
2. Build, run unit tests, and package into `dist/leonida-law/` (plus a release `.tar.gz`):
   ```bash
   ./build.sh
   ```
   *(Optional: pass `GTAVI_EXE=/path/to/game_scarlett_master.exe ./build.sh` to also run the 19-point binary signature audit via [verify_binary.py](verify_binary.py) — requires Python `pefile`.)*
3. Install directly into your PengVIn mods directory (auto-detects `title.mods` from `~/.config/PengVIn/config.toml`, or pass a path):
   ```bash
   ./install.sh
   # or: ./install.sh ~/.local/share/PengVIn/mods
   ```

---

## Compatibility & Notes

- **Tested game build:** Xbox Series GTA VI **1.0.2.1** (`game_scarlett_master.exe`, PE timestamp `1794606036`) running on Linux through **PengVIn** (ABI v1).
- **Safety:** Every runtime detour verifies exact x86-64 prologue bytes before patching and stays inactive during boot/loading screens until gameplay has faded in and collision around the player is loaded.
- **Robbery alarms:** Vanilla GTA VI has its own built-in commercial alarm verification delay between an alarm bell starting and the first police radio chatter; Leonida Law preserves that vanilla behavior while ensuring triggered alarms and CCTV are never suppressed by `Require Witnesses`.

---

## License & Credits

Licensed under the [MIT License](LICENSE).

Created by **skinytea & Neon**.
