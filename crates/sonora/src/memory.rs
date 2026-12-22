use std::time::Duration;

use gpui::App;
use state::Sonora;

/// How often the footprint is logged under debug logging.
const INTERVAL: Duration = Duration::from_secs(10);

/// Keeps glibc to one malloc arena and sends every block of 256 KiB or more straight to mmap.
/// Every arena holds on to the holes its own threads leave, so one shared arena reuses them where
/// several would each keep their own. Call it first thing in `main`, before any thread exists.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn tune() {
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 1024 * 1024);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn tune() {}

/// How often the heap is looked over for pages to hand back.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const TIDY: Duration = Duration::from_secs(60);
/// How much more has to lie free than after the last tidying to be worth another.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const SLACK: usize = 6 * 1024 * 1024;

/// Hands memory the app is done with back to the system for as long as it runs. glibc keeps what
/// is freed between blocks still in use, and reading a new YouTube player frees hundreds of
/// megabytes that way. It runs off the main thread, since it holds the heap while it walks it.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn tidy(cx: &mut App) {
    cx.background_executor()
        .spawn({
            let executor = cx.background_executor().clone();
            async move {
                let mut left = 0;
                loop {
                    executor.timer(TIDY).await;
                    release_files();
                    // SAFETY: mallinfo2 only reads the allocator's own counters.
                    let free = unsafe { libc::mallinfo2() }.fordblks;
                    if free < left + SLACK {
                        left = left.min(free);
                        continue;
                    }
                    let before = resident().unwrap_or_default();
                    // SAFETY: malloc_trim only gives up pages that hold no block in use.
                    let heap = unsafe {
                        libc::malloc_trim(0);
                        libc::mallinfo2()
                    };
                    left = heap.fordblks;
                    log::info!(
                        "memory: handed {} back, the heap holds {} in use, {} resident",
                        mib(before.saturating_sub(resident().unwrap_or_default())),
                        mib(heap.uordblks + heap.hblkhd),
                        mib(resident().unwrap_or_default()),
                    );
                }
            }
        })
        .detach();
}

/// How often the log says what memory the app and the computer are at.
#[cfg(windows)]
const NOTE: Duration = Duration::from_secs(60);

/// Writes down every minute how much memory the app holds and how much the computer has left, so
/// the log of a computer that froze tells whether memory ran out and whether Fuka took it.
#[cfg(windows)]
pub fn note(cx: &mut App) {
    cx.background_executor()
        .spawn({
            let executor = cx.background_executor().clone();
            async move {
                loop {
                    executor.timer(NOTE).await;
                    let (Some((resident, own)), Some((free, left))) = (held(), spare()) else {
                        log::warn!("memory: Windows does not say how much is in use");
                        return;
                    };
                    log::info!(
                        "memory: {} resident, {} own; the computer has {} of RAM free and can hand out {}",
                        mib(resident),
                        mib(own),
                        mib(free),
                        mib(left),
                    );
                }
            }
        })
        .detach();
}

/// Gives back all the memory the app can spare while it is left alone: what is free in the heap
/// goes to the system, and what was not read for a while is put away compressed, where the system
/// compresses rather than writes to a disk. A page that is needed after all comes back on its own,
/// within microseconds. On Windows the system does as much by itself.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn rest(cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            let before = resident().unwrap_or_default();
            release_files();
            // SAFETY: malloc_trim only gives up pages that hold no block in use.
            unsafe { libc::malloc_trim(0) };
            if compresses() {
                put_away();
            }
            log::info!(
                "memory: left alone, handed {} back, {} resident",
                mib(before.saturating_sub(resident().unwrap_or_default())),
                mib(resident().unwrap_or_default()),
            );
        })
        .detach();
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn rest(_cx: &mut App) {}

/// Lets go of the pages of the app's own file and of its fonts. Starting up and opening a page once
/// reads through far more of both than what goes on afterwards needs, and all of it would stay
/// counted as the app's. The pages stay in the system's file cache, so one needed again is back
/// without a read from the disk.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn release_files() {
    gpui_renderer_wgpu::release_fonts();
    let (Ok(app), Ok(smaps)) = (
        std::fs::read_link("/proc/self/exe"),
        std::fs::read_to_string("/proc/self/smaps"),
    ) else {
        return;
    };
    for (start, end) in untouched(&smaps, &app.to_string_lossy()) {
        // SAFETY: the app's file stays mapped where it was loaded until the process ends, and the
        // range was never written to, so its pages read the same from the file.
        unsafe { libc::madvise(start as *mut _, end - start, libc::MADV_DONTNEED) };
    }
}

/// The ranges of `/proc/self/smaps` that map the file `app` read-only and hold nothing but what is
/// in the file. The loader writes addresses into some before it makes them read-only, and those
/// pages exist nowhere else.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn untouched(smaps: &str, app: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut range = None;
    for line in smaps.lines() {
        if let Some(path) = mapping(line) {
            range = (path == app).then(|| readable(line)).flatten();
            continue;
        }
        let mut fields = line.split_whitespace();
        match (fields.next(), fields.next()) {
            (Some("Anonymous:"), Some(own)) if own != "0" => range = None,
            // the last count of a mapping that could still say it holds something of its own
            (Some("Swap:"), Some("0")) => ranges.extend(range.take()),
            _ => {}
        }
    }
    ranges
}

/// The range of a line of `/proc/self/maps` that the process can read and not write.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn readable(line: &str) -> Option<(usize, usize)> {
    let mut fields = line.split_whitespace();
    let (start, end) = fields.next()?.split_once('-')?;
    fields.next()?.starts_with("r-").then_some(())?;
    let start = usize::from_str_radix(start, 16).ok()?;
    let end = usize::from_str_radix(end, 16).ok()?;
    (end > start).then_some((start, end))
}

/// Whether memory put away goes into compressed memory. Put away on a disk it could take long
/// enough to come back for the music to stutter, so then it stays.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn compresses() -> bool {
    let swaps = std::fs::read_to_string("/proc/swaps").unwrap_or_default();
    let mut devices = swaps.lines().skip(1).peekable();
    devices.peek().is_some() && devices.all(|device| device.starts_with("/dev/zram"))
}

/// Puts the app's own anonymous memory away. The stacks stay, since threads are running on them.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn put_away() {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return;
    };
    for (start, end) in maps.lines().filter_map(own) {
        // SAFETY: the range is a mapping of this process, and MADV_PAGEOUT keeps its contents. One
        // unmapped since only makes the call fail.
        unsafe { libc::madvise(start as *mut _, end - start, libc::MADV_PAGEOUT) };
    }
}

/// The range of a line of `/proc/self/maps` that is the app's own memory: the heap, or a private
/// writable mapping of no file.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn own(line: &str) -> Option<(usize, usize)> {
    let path = mapping(line)?;
    let mut fields = line.split_whitespace();
    let (start, end) = fields.next()?.split_once('-')?;
    let perms = fields.next()?;
    if !perms.starts_with("rw") || !perms.ends_with('p') || !matches!(path, "" | "[heap]") {
        return None;
    }
    let start = usize::from_str_radix(start, 16).ok()?;
    let end = usize::from_str_radix(end, 16).ok()?;
    (end > start).then_some((start, end))
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn tidy(_cx: &mut App) {}

/// Logs the memory footprint every `INTERVAL` when debug logging is on for this module, and does
/// nothing otherwise. The log file keeps it off, so it runs only when `RUST_LOG` or `SONORA_LOG`
/// asks for `sonora::memory=debug`.
pub fn watch(cx: &mut App) {
    if !log::log_enabled!(log::Level::Debug) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(INTERVAL).await;
            let probed = cx
                .background_executor()
                .spawn(async { (footprint().unwrap_or_default(), resident()) })
                .await;
            cx.update(|cx| report(probed, cx));
        }
    })
    .detach();
}

fn report(probed: (Footprint, Option<usize>), cx: &mut App) {
    let (footprint, resident) = probed;
    let (entries, bytes) = ui::artwork_usage(cx).unwrap_or((0, 0));
    let queue = Sonora::global(cx).queue.read(cx);
    let past = queue.past().len();
    let ahead = queue.upcoming().len();

    log::debug!(
        "memory: rss {}, heap {}, gpu {}, file {}, artwork {entries} entries / {}, queue {past} past / {ahead} ahead",
        resident.map_or_else(|| "unknown".to_owned(), mib),
        mib(footprint.heap),
        mib(footprint.gpu),
        mib(footprint.file),
        mib(bytes)
    );
}

#[derive(Default)]
struct Footprint {
    heap: usize,
    gpu: usize,
    file: usize,
}

#[cfg(target_os = "linux")]
enum Bucket {
    Heap,
    Gpu,
    File,
}

#[cfg(target_os = "linux")]
fn footprint() -> Option<Footprint> {
    Some(tally(&std::fs::read_to_string("/proc/self/smaps").ok()?))
}

#[cfg(target_os = "linux")]
fn tally(smaps: &str) -> Footprint {
    const GPU: [&str; 6] = [
        "/dev/dri",
        "/dev/nvidia",
        "memfd:",
        "dmabuf",
        "/SYSV",
        "amdgpu",
    ];

    let mut footprint = Footprint::default();
    let mut bucket = Bucket::Heap;

    for line in smaps.lines() {
        if let Some(path) = mapping(line) {
            bucket = match path {
                _ if GPU.iter().any(|kind| path.contains(kind)) => Bucket::Gpu,
                "" => Bucket::Heap,
                _ if path.starts_with('[') => Bucket::Heap,
                _ => Bucket::File,
            };
            continue;
        }
        if let Some(rest) = line.strip_prefix("Rss:") {
            let bytes = rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0)
                * 1024;

            match bucket {
                Bucket::Heap => footprint.heap += bytes,
                Bucket::Gpu => footprint.gpu += bytes,
                Bucket::File => footprint.file += bytes,
            }
        }
    }

    footprint
}

#[cfg(target_os = "linux")]
fn mapping(line: &str) -> Option<&str> {
    let mut fields = line.split_whitespace();
    let range = fields.next()?;
    let perms = fields.next()?;
    if !range.contains('-') || perms.len() != 4 {
        return None;
    }
    if !perms.ends_with('p') && !perms.ends_with('s') {
        return None;
    }

    Some(fields.nth(3).unwrap_or(""))
}

#[cfg(not(target_os = "linux"))]
fn footprint() -> Option<Footprint> {
    None
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::{own, tally, untouched};

    const SMAPS: &str = "\
55d0f4a00000-55d0f4a21000 rw-p 00000000 00:00 0                          [heap]
Rss:                 512 kB
7f9c00000000-7f9c04000000 rw-p 00000000 00:00 0
Rss:                2048 kB
VmFlags: rd wr mr mw me ac
7f9c10000000-7f9c10800000 rw-s 00000000 00:0f 1234       /dev/dri/renderD128
Rss:                4096 kB
7f9c20000000-7f9c20100000 rw-s 00000000 00:01 4321       /memfd:wayland-shm (deleted)
Rss:                1024 kB
7f9c30000000-7f9c30200000 r--p 00000000 103:02 99        /nix/store/libfoo.so
Rss:                 256 kB
7ffd12300000-7ffd12321000 rw-p 00000000 00:00 0          [stack]
Rss:                 128 kB
";

    #[test]
    fn every_mapping_lands_in_a_bucket() {
        let footprint = tally(SMAPS);

        assert_eq!(footprint.heap, (512 + 2048 + 128) * 1024);
        assert_eq!(footprint.gpu, (4096 + 1024) * 1024);
        assert_eq!(footprint.file, 256 * 1024);
    }

    #[test]
    fn only_the_apps_own_memory_is_put_away() {
        let ranges: Vec<_> = SMAPS.lines().filter_map(own).collect();
        assert_eq!(
            ranges,
            [
                (0x55d0_f4a0_0000, 0x55d0_f4a2_1000),
                (0x7f9c_0000_0000, 0x7f9c_0400_0000),
            ]
        );
    }

    #[test]
    fn only_what_the_apps_file_holds_as_well_is_let_go() {
        let smaps = "\
1000-2000 r--p 00000000 103:02 7        /opt/fuka
Anonymous:             0 kB
Swap:                  0 kB
2000-5000 r-xp 00001000 103:02 7        /opt/fuka
Anonymous:             0 kB
Swap:                  0 kB
5000-6000 r--p 00004000 103:02 7        /opt/fuka
Anonymous:             4 kB
Swap:                  0 kB
6000-7000 r--p 00005000 103:02 7        /opt/fuka
Anonymous:             0 kB
Swap:                  4 kB
7000-8000 rw-p 00006000 103:02 7        /opt/fuka
Anonymous:             0 kB
Swap:                  0 kB
8000-9000 r-xp 00000000 103:02 8        /usr/lib/libfoo.so
Anonymous:             0 kB
Swap:                  0 kB
";
        assert_eq!(
            untouched(smaps, "/opt/fuka"),
            [(0x1000, 0x2000), (0x2000, 0x5000)]
        );
    }

    #[test]
    fn counters_ignore_lines_that_only_look_like_mappings() {
        let footprint = tally("VmFlags: rd wr mr mw me ac\nRss:  64 kB\n");

        assert_eq!(footprint.heap, 64 * 1024);
        assert_eq!(footprint.gpu, 0);
        assert_eq!(footprint.file, 0);
    }
}

fn mib(bytes: usize) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024. * 1024.))
}

#[cfg(target_os = "linux")]
fn resident() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kib: usize = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(windows)]
fn resident() -> Option<usize> {
    Some(held()?.0)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn resident() -> Option<usize> {
    None
}

/// How much memory this process has in RAM, and how much it was given that is its own.
#[cfg(windows)]
fn held() -> Option<(usize, usize)> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size,
        ..Default::default()
    };
    // SAFETY: the pointer is to a struct of the size passed along, which is what tells the call
    // that it is the longer of the two it can fill.
    let filled =
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) };
    (filled != 0).then_some((counters.WorkingSetSize, counters.PrivateUsage))
}

/// How much RAM the computer has free, and how much more memory Windows can still hand out.
#[cfg(windows)]
fn spare() -> Option<(usize, usize)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the pointer is to a struct whose first field says how long it is.
    let filled = unsafe { GlobalMemoryStatusEx(&raw mut status) };
    (filled != 0).then_some((
        status.ullAvailPhys as usize,
        status.ullAvailPageFile as usize,
    ))
}
