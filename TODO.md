# TODO

The current status of htop-rs: features that are not implemented yet,
planned enhancements, engineering debt found by review, differences from C
htop, known issues, and notes on how to verify changes. Finished work is
described in [IMPROVEMENTS.md](IMPROVEMENTS.md) and
[ARCHITECTURE.md](ARCHITECTURE.md), not here.

## Unimplemented Meters

The following meters have stub implementations that display "Not implemented".
Total: **3 meters** in 2 files.

### Cross-platform meters (1)

| Meter | File | Description |
|-------|------|-------------|
| GPU | `gpu_meter.rs` | GPU utilization (requires driver-specific code) |

### Linux-only meters (2)

| Meter | File | Description |
|-------|------|-------------|
| ZFSARC | `zfs_arc_meter.rs` | ZFS ARC cache statistics |
| ZFSCARC | `zfs_arc_meter.rs` | ZFS Compressed ARC stats |

### Implementation notes

- **ZFS meters** require `/proc/spl/kstat/zfs/arcstats` (ZFS on Linux)
- **GPU meter** is complex due to driver-specific interfaces (see GPU metrics section below)
- **Colours**: every colour comes from a semantic role in `src/ui/palette.rs`.
  The ZFS meters need series roles added there (one per segment, like
  `MemoryColors`, `ZramColors` and `huge_pages`), not per-scheme colour
  assignments. The old `Zfs*` colour elements were removed because nothing
  used them. (PSI's three averages use the existing recency roles,
  `value_strong`, `value` and `value_weak`, as C htop's colours match the
  load averages' in every scheme.)
- Meter data beyond the Machine's scan goes through
  `meters/meter_bg_scanner.rs`: a few small /proc or /sys reads are a cheap
  kind, read by the header at each refresh; anything that runs a command or
  may block is a slow kind, run on a thread of its own (`run_command` adds a
  timeout). Nothing that touches the filesystem should run in a meter's
  `update()`. Per-process expensive reads go through `platform/bg_scanner.rs`.

## Unimplemented Columns

### Delay accounting columns (Linux taskstats)
Implement `PercentCpuDelay`, `PercentIODelay`, `PercentSwapDelay` columns which show scheduling delay percentages. The `cpu_delay_percent` field exists on `Process` but nothing fills it.

**Requirements:**
- Linux netlink socket with `NETLINK_GENERIC` family
- `TASKSTATS` genetlink family for per-task delay accounting
- Requires `CAP_NET_ADMIN` capability or root privileges
- Kernel config: `CONFIG_TASKSTATS`, `CONFIG_TASK_DELAY_ACCT`

**Implementation approach:**
1. Create netlink socket and resolve TASKSTATS family ID
2. Send `TASKSTATS_CMD_GET` with `TASKSTATS_CMD_ATTR_PID` for each process
3. Parse response for `cpu_delay_total`, `blkio_delay_total`, `swapin_delay_total` (in nanoseconds)
4. Calculate percentage: `delay_total / (delay_total + run_time) * 100`

**Reference:**
- C htop: `linux/LinuxProcessTable.c` - `LinuxProcessTable_readDelayAcctData()`
- Linux kernel: `include/uapi/linux/taskstats.h`
- Documentation: `Documentation/accounting/delay-accounting.rst`

### GPU metrics columns (Linux DRM)
Implement `GpuTime` and `GpuPercent` columns for GPU usage per process.

**Requirements:**
- Linux DRM (Direct Rendering Manager) subsystem
- `/sys/class/drm/card*/device/` for GPU enumeration
- `/proc/[pid]/fdinfo/` for per-process GPU usage (driver-specific)
- Supported drivers: i915 (Intel), amdgpu (AMD), nvidia (requires nvidia-smi or NVML)

**Implementation approach:**
1. Enumerate GPUs from `/sys/class/drm/`
2. For each process, scan `/proc/[pid]/fdinfo/*` for DRM file descriptors
3. Parse driver-specific fields:
   - i915/amdgpu: `drm-engine-*` fields show nanoseconds of GPU time
   - nvidia: Use NVML library or parse `nvidia-smi` output
4. Calculate GPU % based on time delta between scans

**Reference:**
- C htop: `linux/GPU.c`, `linux/LinuxProcess.c` GPU-related code
- Kernel docs: `Documentation/gpu/drm-usage-stats.rst`

**Notes:**
- This is complex due to driver-specific formats
- May want to make this optional/feature-gated
- Consider caching GPU enumeration (GPUs don't change at runtime)
- The per-process reads belong in the Linux background scanner

## Feature Enhancements

### FreeBSD platform support
Add FreeBSD as a supported platform. This would involve:

- Implementing `freebsd/` platform module (similar to `linux/` and `darwin/`)
- Process reading via `kvm_getprocs()` or `sysctl()` with `KERN_PROC`
- CPU stats from `kern.cp_time` sysctl
- Memory stats from `vm.stats.*` sysctls
- Swap info from `kvm_getswapinfo()`
- Network I/O from `net.link` sysctls
- Disk I/O from `devstat`
- ZFS support (needs the ZFS meters above, plus a FreeBSD data source)
- A `scan_tables` implementation; the table scanner thread and the rest of
  the UI are platform-independent

Reference: C htop's `freebsd/` directory for implementation details.

### Context-sensitive meter help (F1 in Meters setup)
The F1 Help screen doesn't cover details of individual meters. Add a Help command in the Meters setup panel that shows detailed information about the currently selected meter.

**Current state:**
- Meters setup has function bars: `meters_bar`, `meters_moving_bar`, `meters_available_bar`
- F1 slot is currently unused in these function bars
- Meters have `name()` and `caption()` but no `description()` method
- C htop has an optional `description` field in `MeterClass` (e.g., "Network bytes & packets received/sent per second")

**Implementation:**
1. Add `fn description(&self) -> Option<&'static str>` to `Meter` trait in `src/meters/mod.rs`
2. Add descriptions to each meter (can reference C htop's descriptions where available)
3. Add `("Help", "F1")` to `meters_bar`, `meters_moving_bar`, and `meters_available_bar`
4. Create a meter help popup/overlay that displays:
   - Meter name and description
   - Supported display modes (Bar, Text, Graph, LED)
   - Color legend using the palette's series roles, so it is right in every scheme
   - Platform availability (Linux only, macOS only, etc.)
5. Handle F1 key in meters panel input handling

**Files affected:**
- `src/meters/mod.rs` - Add `description()` to trait
- `src/meters/*.rs` - Add descriptions to each meter
- `src/ui/setup/mod.rs` - Add F1 to function bars, handle key, render help popup

## Engineering Backlog

Found by a review in November 2026. None of these change behaviour on their
own; they make the code safer or easier to read.

### Readability

- Very long functions: `show_strace`, the CPU meter `draw` and `handle_key`
  (400 to 600 lines each).

## Differences from C htop

The merged command (`Process::build_merged_command` and its helpers) differs
from C htop's `Process_makeCommandStr` in ways that change ordinary output:

- comm counts as the exe's name when it is a prefix of it. C needs an exact
  match unless comm was cut to 15 bytes, so for exe `python3.12` and comm
  `python3` it shows `python3.12│python3│…` where we hide `python3`.
- Stripping a relative exe path (`bin/app` for `/usr/bin/app`) never matches:
  the program name of a relative first argument starts at 0, where C starts
  it after the last `/`.
- C's exe match also corrects the program name's range (start and length),
  which the plain command uses; ours does not, so a rewritten argv such as
  `gdm-session-worker [pam/gdm-autologin]` highlights the whole argument.

Tree view treats every process with ppid 0 as a root, even where PID 0
exists. C htop draws macOS's launchd (ppid 0) under kernel_task (PID 0).
Here both are kernel threads, hidden by default, and following C htop would
draw the whole tree a level deep under two hidden rows.

The Systemd meters read `systemctl show`, C htop's fallback; C htop first
asks systemd over D-Bus through libsystemd. With `--readonly`, which runs no
commands, they show N/A, where C htop still reads them over D-Bus. The
same holds for the macOS battery, which comes from `pmset` here and from
IOKit in C htop.

`Settings::readonly` means both `--readonly` and "the config file cannot be
written", so an unwritable htoprc also disables killing and renicing. The
meters use a separate process-wide flag for `--readonly` alone; the field
should be split.

## Known Issues

- **Kitty keyboard protocol**: htop-rs has known compatibility issues with
  terminal emulators that use the
  [Kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
  If keyboard input misbehaves, disable the Kitty keyboard protocol in the
  terminal's settings.

Found by reviews in December 2026:

- The Setup screen (F2) asks for no table scans, so the Tasks meter's counts
  stand still while it is open, and the first refresh after it averages
  per-process CPU% and I/O rates over the whole visit. It could ask the
  table scanner for snapshots, as the main screen does.
- Text-mode meters run past a narrow column into the next one (or wrap at
  the screen's edge); only the Systemd meters are clipped to their width,
  with `draw_text_segments_clipped`. C htop clips every text meter.
- Setup > Screens: the screens and Active Columns lists never scroll, so
  items past the panel's height can be neither seen nor clicked (nor a
  column dropped last by clicking below a full list).
- Tree view leaves out processes whose parent links form a cycle, with
  everything under them. A cycle can come from PID reuse between reading
  two processes (a stale ppid naming a new child). C htop adds such
  processes as roots.
- Leaving tree view with F5 sorts the list by the key and direction last
  chosen in tree view (F6 there also sets the machine's sort), not the
  screen's own list sort.

## Verifying Changes

- `HTOP_DEBUG_TIMING=1` prints per-phase tick timings on the UI thread, the
  scan time on the worker, and the full redraw time. `HTOP_DEBUG_COLORS=1`
  prints the colour count the terminal was detected with; check it first when
  a colour looks wrong on one machine.
- Drive the app under a pseudo-terminal rather than judging by eye: spawn it
  with Python's `pty`, send keys (`\x1b[B` for Down, `\x1b[12~` for F2,
  `\t` for the next screen tab), and either timestamp every output read to
  measure latency, or replay the captured bytes into a character grid,
  tracking SGR codes per cell, to check what each cell ended up showing. The
  raw capture accumulates every draw, so only a replay tells you the final
  state.
- Compare against C htop on the same machine where it is installed; the
  ppc64le box has it, macOS does not.
- Check sorting by configuring each key in `htoprc`, letting a few ticks
  pass, replaying the final screen and asserting the visible rows are ordered.
