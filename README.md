# ROEZFETCHRS

**Personalized terminal identity & system dashboard, written in Rust.**
Like Neofetch, but the logo is *your name* in ASCII art.

![ROEZFETCHRS preview](assets/preview.png)

```text
██████╗  ██████╗ ███████╗███████╗    OS       : Ubuntu 22.04 LTS
██╔══██╗██╔═══██╗██╔════╝╚══███╔╝    Host     : thinkpad-x390
██████╔╝██║   ██║█████╗    ███╔╝     Kernel   : Linux 6.5.0-44-generic
██╔══██╗██║   ██║██╔══╝   ███╔╝      Uptime   : 2 hours, 37 minutes
██║  ██║╚██████╔╝███████╗███████╗    CPU      : Intel(R) Core(TM) i5-8365U (8)
╚═╝  ╚═╝ ╚═════╝ ╚══════╝╚══════╝    Memory   : 2.1 GiB / 7.7 GiB
                                     Storage  : 120.0 GiB / 476.0 GiB
Good Morning, ROEZ!                  Terminal : XFCE Terminal
```

## Features

- Your name or numbers as shadow-style ASCII art (`█` letters with a `╗ ║ ╝` outline; A-Z, 0-9, spaces).
- Solid colors and gradients, true-color with automatic 256 / 16 / no-color fallback.
- System dashboard: OS, hostname, kernel, uptime, CPU, memory, storage, terminal.
- Time-based greeting, or your own text.
- Three layouts (`compact`, `boxed`, `stacked`) that adapt to narrow terminals.
- JSON config and an interactive first-run setup.
- One self-contained binary, no runtime dependencies, no crates, fully offline.

## Install

You need Rust 1.70 or newer. On Kali / Debian / Ubuntu: `sudo apt install cargo`.
Anywhere else: <https://rustup.rs>.

```bash
git clone https://github.com/<your-username>/roezfetchrs.git
cd roezfetchrs
cargo build --release
sudo install -m 755 target/release/roezfetchrs /usr/local/bin/roezfetchrs
```

`install` overwrites an older copy, so re-running it is always safe. The binary is
self-contained: the ASCII glyphs are compiled in, so you can delete the source folder afterwards.

Run it from anywhere:

```bash
roezfetchrs
```

### Show it on every new terminal

```bash
echo 'roezfetchrs' >> ~/.zshrc    # zsh (Kali default)
echo 'roezfetchrs' >> ~/.bashrc   # bash
```

### Update / uninstall

```bash
git pull && cargo build --release && sudo install -m 755 target/release/roezfetchrs /usr/local/bin/roezfetchrs
sudo rm /usr/local/bin/roezfetchrs
```

## Usage

```bash
roezfetchrs                  # first run starts the setup, later runs just print
roezfetchrs --setup          # run the interactive setup again
roezfetchrs --config my.json # use another config file
roezfetchrs --no-color       # plain output
roezfetchrs --width 80       # force terminal width (handy for screenshots)
roezfetchrs --version
```

### First-run setup

1. Enter your username
2. Choose solid color or gradient
3. Pick the colors (presets or your own)
4. Automatic or custom greeting
5. Pick the dashboard layout
6. Preview, then save (`y`), use once (`n`) or start over (`r`)

Press `Ctrl+D` to cancel the setup (defaults are used for that run, nothing is saved).

## Configuration

The config is `~/.config/roezfetchrs/config.json` (or `$XDG_CONFIG_HOME/roezfetchrs/config.json`).
`config.example.json` in this repository is the public template. Edit the file by hand or
re-run `--setup`.

```json
{
    "username": "ROEZ",
    "color_mode": "gradient",
    "solid_color": "cyan",
    "gradient_colors": ["purple", "pink"],
    "greeting": "auto",
    "show_ascii": true,
    "show_system_info": true,
    "layout": "compact"
}
```

| Key | Values | Default |
|---|---|---|
| `username` | up to 24 characters; letters, digits, spaces are drawn as ASCII art | OS user |
| `color_mode` | `solid`, `gradient` | `gradient` |
| `solid_color` | `red green blue cyan magenta yellow white` (also `purple pink orange` or `#rrggbb`) | `cyan` |
| `gradient_colors` | list of 2 or more colors (names or `#hex`) | `["purple", "pink"]` |
| `greeting` | `"auto"` or custom text; `{username}` and `{greeting}` are replaced | `auto` |
| `show_ascii` | `true`, `false` | `true` |
| `show_system_info` | `true`, `false` | `true` |
| `layout` | `compact`, `boxed`, `stacked` | `compact` |

Invalid values never crash the program: they are reported on stderr and replaced by the
default. A broken `config.json` is never overwritten.

### Greeting schedule (`"greeting": "auto"`)

| Local time | Greeting |
|---|---|
| 05:00-10:59 | Good Morning |
| 11:00-14:59 | Good Afternoon |
| 15:00-17:59 | Good Day |
| 18:00-04:59 | Good Evening |

Custom example: `"greeting": "Welcome back, {username}!"` prints `Welcome back, ROEZ!`.

## ASCII library customization

```text
library/
├── letters/   A.txt ... Z.txt
└── numbers/   0.txt ... 9.txt
```

The files in this repository are compiled into the binary. To change a glyph without
rebuilding, put a file with the same name in `~/.config/roezfetchrs/library/letters/` (or
`numbers/`); it replaces the built-in one.

- One file per character; the file name is the character (`R.txt` draws `R`).
- Draw with any characters (default `█`, box-drawing `═║╔╗╚╝` and `▄▀` for the Q tail).
- Keep all glyphs the same height (the default font is 6 rows tall).
- Glyph widths may differ (`I` is 3 wide, `M` is 11). Short rows are padded to the glyph width,
  so keep trailing spaces if a glyph needs room on the right. Glyphs touch each other: the
  `╗ ║ ╝` shadow column is what separates letters. Words are separated by 4 spaces.
- Unreadable or empty override files produce a warning and the built-in glyph is kept.
- Characters without a glyph (`-`, `!`, emoji...) are skipped and reported; accents are folded
  (`É` becomes `E`); lowercase is drawn as uppercase.

## Color customization

- **Solid:** set `"color_mode": "solid"` and `"solid_color"`.
- **Gradient:** set `"color_mode": "gradient"` and `"gradient_colors"`. Presets:
  Purple to Pink, Blue to Cyan, Red to Orange, Green to Cyan. Custom example:
  `["#ff8800", "red", "#6a00ff"]`. The gradient runs left to right across the ASCII art.
- Colors too dark for a dark background are lightened automatically.
- Terminal support is detected automatically: true-color, then 256, then 16 colors.
  Output is plain when piped or when `NO_COLOR` is set. `FORCE_COLOR=1` forces color.

## Testing

```bash
cargo test
```

The suite covers single/multi-character and numeric rendering, spaces, unsupported
characters, solid and gradient colors, color fallbacks, config creation/loading/validation,
greeting boundaries, system-info parsing, small terminal widths, and three golden dashboard
layouts (`compact`, `boxed`, `stacked`).

## Platform support

| Platform | Status |
|---|---|
| Linux (including WSL) | Full: every dashboard field |
| macOS | Builds; some fields show `Unavailable` |
| Windows | Builds; some fields show `Unavailable` |

System information is read from `/proc`, `/etc/os-release` and `df`; a field that cannot be
read shows `Unavailable` and the rest still work.

## Project structure

```text
roezfetchrs/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── LICENSE
├── .gitignore
├── config.example.json     public config template
├── library/
│   ├── letters/            A.txt ... Z.txt
│   └── numbers/            0.txt ... 9.txt
├── src/
│   ├── main.rs             entry point, argument parsing
│   ├── dashboard.rs        layout (compact / boxed / stacked)
│   ├── setup.rs            interactive setup
│   ├── ascii_renderer.rs   glyph loading and banner rendering
│   ├── color_engine.rs     solid + gradient ANSI colors, fallbacks
│   ├── system_info.rs      OS and hardware detection
│   ├── greeting.rs         time-based greetings
│   ├── config_manager.rs   load, validate, save JSON config
│   └── json.rs             small JSON reader/writer (std only)
└── assets/
    └── preview.png
```

## Troubleshooting

| Problem | Fix |
|---|---|
| `command not found` | Run the `sudo install ...` line again from inside the `roezfetchrs` folder. |
| `cargo: command not found` | `sudo apt install cargo`, or install from <https://rustup.rs>. |
| No colors | Output is piped, `NO_COLOR` is set, or `TERM=dumb`. Try `FORCE_COLOR=1 roezfetchrs`. |
| Colors look banded | Terminal lacks true-color. Set `COLORTERM=truecolor` if it supports it. |
| Broken or gappy letters | Use a monospace font with box-drawing support (DejaVu Sans Mono, JetBrains Mono, Nerd Fonts) and line spacing 1.0. |
| `#`, `=`, `+` instead of blocks | Locale is not UTF-8; the ASCII fallback is used. Switch to a UTF-8 locale. |
| Layout is stacked | Terminal is too narrow for side-by-side (about 80+ columns for a 4-letter name). Widen it or use a shorter name. |
| `Unavailable` in a field | That value could not be read on this system; the rest still work. |
| Warning about config | `config.json` has an invalid value. Fix it or run `roezfetchrs --setup`. |
| Start over | Delete `~/.config/roezfetchrs/config.json` and run again. |

## License

MIT, see [LICENSE](LICENSE).
