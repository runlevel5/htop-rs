# htop-rs

<img src="logo-small.png" alt="htop-rs">

A Rust port of [htop](https://htop.dev/), the beloved interactive process viewer.

## What is this?

htop-rs aims to be a **1:1 faithful recreation** of htop's user interface and functionality, implemented entirely in Rust. If you're familiar with htop, you should feel right at home.

## Why?

This project exists to explore Rust and experiment with new patterns and architectures—free from the technical debt that accumulates in any long-lived C codebase. It's a learning exercise, a playground for ideas, and hopefully a useful tool.

Goals:
- Match htop's UI pixel-for-pixel (or character-for-character)
- Maintain feature parity with C htop
- Explore Rust idioms for systems programming
- Experiment with architectural improvements

Non-goals:
- Adding features that diverge from htop's design philosophy

## Installing

### Fedora

Use `tle/power` COPR:

```sh
sudo dnf copr enable tle/power
sudo dnf --refresh update
sudo dnf install htop-rs
```

### Homebrew (macOS and Linux)

The repository is its own Homebrew tap:

```sh
brew tap runlevel5/htop-rs https://github.com/runlevel5/htop-rs
brew install htop-rs
```

This builds the latest release from source. To build the current `main`
branch instead, use `brew install --HEAD htop-rs`.

## Building

```bash
cargo build --release
```

### Dependencies

- Rust 1.88+

No external libraries required - htop-rs uses a pure Rust terminal implementation.

## Running

```bash
cargo run --release
```

Or after building:
```bash
./target/release/htop-rs
```

## Current Status

**Work in progress.** Many features work, but not everything is implemented yet.

Working:
- Process list with sorting and filtering
- Tree view
- Meters: CPU, Memory, Swap, Load average, Tasks, Uptime, Battery, Disk I/O, Network I/O, Clock and more
- Multiple meter display modes (Bar, Text, Graph, LED, and a stacked graph mode new to htop-rs)
- Setup screen (F2) with meter configuration
- Color themes
- Keyboard navigation
- Process actions (kill, nice, etc.)

Not yet implemented:
- Some meters are stubs that display "Not implemented": GPU, and on Linux the PSI, Zram, ZFS ARC, HugePages, SELinux, Systemd and DiskIOTime meters
- Delay accounting columns (`PercentCpuDelay`, `PercentIODelay`, `PercentSwapDelay`)
- GPU columns (`GpuTime`, `GpuPercent`)

See [TODO.md](TODO.md) for the full list.

## Known Issues

- **Kitty Keyboard Protocol**: htop-rs has known compatibility issues with terminal emulators that use the [Kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/). If you experience keyboard input problems, it is advised to disable the Kitty keyboard protocol in your terminal settings.

## Platform Support

| Platform | Status |
|----------|--------|
| Linux    | Primary target, most complete |
| macOS    | Supported, some features limited |
| IBM AIX  | Supported on AIX 7.3 (POWER), some features limited |
| FreeBSD  | Planned (see TODO.md) |

### AIX notes

- Build with the IBM Open SDK for Rust on AIX in 64-bit mode (`OBJECT_MODE=64`). Use the `release-aix` profile for optimised builds, which works around SDK bugs with LTO and stripped proc-macros:

  ```sh
  cargo build --profile release-aix
  ```
- Process data comes from `getprocs64()`/`getthrds64()`/`getargs()` and system statistics from libperfstat. The struct layouts are pinned by compile-time checks; `tools/aix_layout.c` prints the layouts of the running release for comparison.
- On SMT systems AIX accounts process CPU time by PURR, so a process saturating one logical CPU shows its share of the physical core in `CPU%`, while the per-CPU meters use logical clock ticks like `vmstat`.
- Not available yet: per-thread rows, the executable path and working directory of processes, and the file descriptor meter.

## Contributing

Contributions are **greatly welcome**! Whether it's:

- Implementing missing features
- Fixing bugs
- Improving documentation
- Adding tests
- Platform-specific improvements

Feel free to open issues or submit pull requests.

## Vision

See [TODO.md](TODO.md) for unimplemented features, planned enhancements and architectural ideas.

## License

GPL-2.0-or-later (same as htop)

## Acknowledgments

- The [htop](https://htop.dev/) project and its maintainers
- [btop++](https://github.com/aristocratos/btop) for inspiration on conservative threading design
- Everyone who has contributed to htop over the years
