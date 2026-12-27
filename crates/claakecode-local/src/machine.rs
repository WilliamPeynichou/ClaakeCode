//! What this computer offers to a model. A first idea only: the measure of a model tells the truth.

use std::{path::Path, process::Command, sync::OnceLock};

use serde::Serialize;
use sysinfo::{Disks, System};

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

/// Below this, a card is there for the screen and Ollama leaves the work to the processor.
const USEFUL_CARD: u64 = 4 * GIB;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    pub chip: String,
    pub memory_bytes: u64,
    /// `None`: the processor does all the work.
    pub graphics: Option<Graphics>,
    /// On the disk that keeps the models.
    pub free_disk_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Graphics {
    pub name: String,
    /// What a model can use.
    pub memory_bytes: u64,
    /// Same memory as the rest of the computer (Apple chips).
    pub shared: bool,
}

impl Machine {
    /// Runs small programs the first time: not for the thread of the interface.
    pub fn detect() -> Self {
        static HARDWARE: OnceLock<(String, u64, Option<Graphics>)> = OnceLock::new();
        let (chip, memory_bytes, graphics) = HARDWARE.get_or_init(hardware).clone();
        Self { chip, memory_bytes, graphics, free_disk_bytes: free_disk() }
    }

    /// Memory a model can take at full speed: that of the graphics card, or a part of the computer's.
    pub fn room(&self) -> u64 {
        self.graphics.as_ref().map_or_else(|| self.shared_memory(), |card| card.memory_bytes)
    }

    /// Memory it can take at all: Ollama leaves to the processor what the card cannot hold.
    pub fn most(&self) -> u64 {
        self.room().max(self.shared_memory())
    }

    /// The rest is for the system and the other applications.
    fn shared_memory(&self) -> u64 {
        self.memory_bytes / 10 * 7
    }
}

fn hardware() -> (String, u64, Option<Graphics>) {
    let Ok(mut system) = System::new() else { return Default::default() };
    system.refresh_memory();
    system.refresh_cpu_all();
    let chip = system.cpus().first().map(|cpu| short_name(cpu.brand())).unwrap_or_default();
    let memory = system.total_memory();
    let graphics = graphics(&chip, memory);
    (chip, memory, graphics)
}

/// `Intel(R) Core(TM) i5-1038NG7 CPU @ 2.00GHz` is an `Intel Core i5-1038NG7`.
fn short_name(brand: &str) -> String {
    let brand = brand.split(" @ ").next().unwrap_or(brand).replace("(R)", "").replace("(TM)", "").replace(" CPU", "");
    brand.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(target_os = "macos")]
fn graphics(chip: &str, memory: u64) -> Option<Graphics> {
    // Ollama only uses the graphics of the Apple chips.
    chip.starts_with("Apple").then(|| {
        let chosen = output("/usr/sbin/sysctl", &["-n", "iogpu.wired_limit_mb"]).and_then(|text| text.trim().parse().ok());
        Graphics { name: chip.to_string(), memory_bytes: apple_share(memory, chosen.unwrap_or(0)), shared: true }
    })
}

#[cfg(target_os = "linux")]
fn graphics(_chip: &str, _memory: u64) -> Option<Graphics> {
    nvidia().or_else(|| {
        let cards = std::fs::read_dir("/sys/class/drm").ok()?.filter_map(|card| {
            let device = card.ok()?.path().join("device");
            let memory = std::fs::read_to_string(device.join("mem_info_vram_total")).ok()?.trim().parse().ok()?;
            let name = std::fs::read_to_string(device.join("product_name")).ok().map(|name| name.trim().to_string());
            Some((name.filter(|name| !name.is_empty()).unwrap_or_else(|| "AMD Radeon".into()), memory))
        });
        together(cards.collect())
    })
}

#[cfg(windows)]
fn graphics(_chip: &str, _memory: u64) -> Option<Graphics> {
    const DISPLAYS: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    nvidia().or_else(|| together(registry_cards(&output("reg", &["query", DISPLAYS, "/s"])?)))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn graphics(_chip: &str, _memory: u64) -> Option<Graphics> {
    None
}

/// macOS keeps a part of the memory away from the graphics, unless the user chose a limit.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn apple_share(memory: u64, chosen_mib: u64) -> u64 {
    match chosen_mib {
        0 if memory > 32 * GIB => memory / 4 * 3,
        0 => memory / 3 * 2,
        limit => limit * MIB,
    }
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn nvidia() -> Option<Graphics> {
    together(nvidia_cards(&output("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])?))
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn nvidia_cards(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|line| {
            let (name, memory) = line.rsplit_once(',')?;
            Some((name.trim().to_string(), memory.trim().parse::<u64>().ok()? * MIB))
        })
        .collect()
}

/// `reg query <display adapters> /s`: one block per adapter, with its name and its memory.
#[cfg_attr(not(windows), allow(dead_code))]
fn registry_cards(text: &str) -> Vec<(String, u64)> {
    let value = |line: &str, name: &str, kind: &str| {
        let rest = line.trim().strip_prefix(name)?.trim_start().strip_prefix(kind)?;
        Some(rest.trim().to_string())
    };
    text.split("HKEY_LOCAL_MACHINE")
        .filter_map(|block| {
            let name = block.lines().find_map(|line| value(line, "DriverDesc", "REG_SZ"))?;
            let memory = block.lines().find_map(|line| value(line, "HardwareInformation.qwMemorySize", "REG_QWORD"))?;
            Some((name, u64::from_str_radix(memory.strip_prefix("0x")?, 16).ok()?))
        })
        .collect()
}

/// Ollama spreads a model over several cards.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn together(cards: Vec<(String, u64)>) -> Option<Graphics> {
    let useful: Vec<_> = cards.into_iter().filter(|(_, memory)| *memory >= USEFUL_CARD).collect();
    let (name, _) = useful.first()?;
    let name = if useful.len() > 1 { format!("{} × {name}", useful.len()) } else { name.clone() };
    Some(Graphics { name, memory_bytes: useful.iter().map(|(_, memory)| memory).sum(), shared: false })
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    claakecode_core::computer::clean(&mut command).args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn free_disk() -> Option<u64> {
    let folder = std::env::var_os("OLLAMA_MODELS")
        .or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }))?;
    Disks::new_with_refreshed_list()
        .ok()?
        .iter()
        .filter(|disk| Path::new(&folder).starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(sysinfo::Disk::available_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_is_described() {
        let machine = Machine::detect();
        assert!(!machine.chip.is_empty() && machine.memory_bytes > GIB, "{machine:?}");
        assert!(machine.free_disk_bytes.is_some_and(|free| free > 0), "{machine:?}");
        assert!(machine.room() > 0);
    }

    #[test]
    fn a_small_card_does_not_hide_the_memory_of_the_computer() {
        let machine = |card: Option<u64>| Machine {
            chip: String::new(),
            memory_bytes: 64 * GIB,
            graphics: card.map(|memory| Graphics { name: String::new(), memory_bytes: memory * GIB, shared: false }),
            free_disk_bytes: None,
        };
        let gib = |bytes: u64| bytes / GIB;
        assert_eq!((gib(machine(Some(8)).room()), gib(machine(Some(8)).most())), (8, 44));
        assert_eq!((gib(machine(Some(96)).room()), gib(machine(Some(96)).most())), (96, 96));
        assert_eq!((gib(machine(None).room()), gib(machine(None).most())), (44, 44));
    }

    #[test]
    fn the_chip_is_named_as_on_the_box() {
        assert_eq!(short_name("Intel(R) Core(TM) i5-1038NG7 CPU @ 2.00GHz"), "Intel Core i5-1038NG7");
        assert_eq!(short_name("AMD Ryzen 7 7840U w/ Radeon 780M Graphics  "), "AMD Ryzen 7 7840U w/ Radeon 780M Graphics");
        assert_eq!(short_name("Apple M5 Pro"), "Apple M5 Pro");
    }

    #[test]
    fn an_apple_chip_shares_its_memory_with_the_model() {
        assert_eq!(apple_share(64 * GIB, 0), 48 * GIB);
        assert_eq!(apple_share(24 * GIB, 0), 16 * GIB);
        assert_eq!(apple_share(64 * GIB, 57_344), 56 * GIB);
    }

    #[test]
    fn several_cards_add_up_and_a_small_one_is_ignored() {
        let two = nvidia_cards("NVIDIA GeForce RTX 3090, 24576\nNVIDIA GeForce RTX 3090, 24576\n");
        assert_eq!(together(two), Some(Graphics { name: "2 × NVIDIA GeForce RTX 3090".into(), memory_bytes: 48 * GIB, shared: false }));
        assert_eq!(together(nvidia_cards("NVIDIA GeForce MX150, 2048")), None);
        assert_eq!(together(nvidia_cards("No devices were found")), None);
    }

    #[test]
    fn the_cards_of_windows_are_read_in_the_registry() {
        let text = r"
HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000
    DriverDesc    REG_SZ    AMD Radeon RX 7900 XTX
    HardwareInformation.MemorySize    REG_DWORD    0xfff00000
    HardwareInformation.qwMemorySize    REG_QWORD    0x600000000

HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0001
    DriverDesc    REG_SZ    Intel(R) UHD Graphics 770
    HardwareInformation.qwMemorySize    REG_QWORD    0x8000000

HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\Properties
";
        let card = together(registry_cards(text)).unwrap();
        assert_eq!((card.name.as_str(), card.memory_bytes), ("AMD Radeon RX 7900 XTX", 24 * GIB));
    }
}
